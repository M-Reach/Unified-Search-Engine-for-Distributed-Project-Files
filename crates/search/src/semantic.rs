//! Lightweight 384-dimensional subword & phrase vector embeddings for offline semantic
//! and hybrid (Reciprocal Rank Fusion) search.

use std::collections::HashMap;

use crate::RawSearchHit;

pub const EMBEDDING_DIM: usize = 384;
pub const EMBEDDING_MODEL_NAME: &str = "local-subword-384-v1";

#[derive(Debug, Default, Clone)]
pub struct LocalSemanticEmbedder;

impl LocalSemanticEmbedder {
    pub fn new() -> Self {
        Self
    }

    pub fn model_name(&self) -> &'static str {
        EMBEDDING_MODEL_NAME
    }

    /// Generate a 384-dimensional L2-normalized embedding from document title + body text.
    /// Uses signed feature hashing over words, word bigrams, and character 3/4-grams so
    /// morphological variants ("structure" / "structural", "inspecting" / "inspection")
    /// and multi-word concepts ("smart building") map to nearby vectors.
    pub fn embed(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0_f32; EMBEDDING_DIM];

        // Cap scanned characters so huge documents remain sub-millisecond
        let sample: String = text.chars().take(16_000).collect();
        let tokens: Vec<String> = sample
            .split(|c: char| !c.is_alphanumeric())
            .map(|w| w.to_lowercase())
            .filter(|w| w.len() >= 2 && !is_stopword(w))
            .collect();

        if tokens.is_empty() {
            return vec;
        }

        // 1. Word-level features
        for token in &tokens {
            add_hashed_feature(&mut vec, token.as_bytes(), 2.0);

            // 2. Character 3-grams and 4-grams (subword morphology)
            let chars: Vec<char> = token.chars().collect();
            if chars.len() >= 4 {
                for n in [3usize, 4usize] {
                    if chars.len() >= n {
                        for window in chars.windows(n) {
                            let gram: String = window.iter().collect();
                            add_hashed_feature(&mut vec, gram.as_bytes(), 0.65);
                        }
                    }
                }
            }
        }

        // 3. Word bigrams (phrase-level semantics)
        for pair in tokens.windows(2) {
            let bigram = format!("{}_{}", pair[0], pair[1]);
            add_hashed_feature(&mut vec, bigram.as_bytes(), 1.5);
        }

        l2_normalize(&mut vec);
        vec
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn add_hashed_feature(vec: &mut [f32], feature: &[u8], weight: f32) {
    let h = fnv1a_64(feature);
    let idx = (h as usize) % vec.len();
    let sign = if (h >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
    vec[idx] += sign * weight;
}

fn l2_normalize(vec: &mut [f32]) {
    let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 1e-8 {
        for v in vec.iter_mut() {
            *v /= norm;
        }
    }
}

fn is_stopword(w: &str) -> bool {
    matches!(
        w,
        "the" | "and" | "for" | "with" | "that" | "this" | "from" | "are" | "was" | "were"
            | "have" | "has" | "had" | "not" | "but" | "you" | "your" | "our" | "their"
            | "into" | "about" | "over" | "under" | "between" | "also" | "can" | "will"
    )
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum::<f32>()
}

pub fn encode_vector(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vec.len() * 4);
    for &v in vec {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

pub fn decode_vector(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

/// Merge keyword (BM25) hits and semantic (vector cosine) hits using Reciprocal Rank Fusion (RRF).
pub fn reciprocal_rank_fusion(
    keyword_hits: &[RawSearchHit],
    semantic_hits: &[(String, f32)],
    limit: usize,
) -> Vec<RawSearchHit> {
    const K: f32 = 60.0;
    let mut scores: HashMap<String, f32> = HashMap::new();
    let mut snippets: HashMap<String, Option<String>> = HashMap::new();

    for (rank, hit) in keyword_hits.iter().enumerate() {
        *scores.entry(hit.doc_id.clone()).or_insert(0.0) += 1.0 / (K + (rank as f32) + 1.0);
        snippets.insert(hit.doc_id.clone(), hit.snippet_html.clone());
    }

    for (rank, (doc_id, _sim)) in semantic_hits.iter().enumerate() {
        *scores.entry(doc_id.clone()).or_insert(0.0) += 1.0 / (K + (rank as f32) + 1.0);
    }

    let mut ranked: Vec<(String, f32)> = scores.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.truncate(limit);

    let max_score = ranked.first().map(|(_, s)| *s).unwrap_or(1.0).max(1e-6);

    ranked
        .into_iter()
        .map(|(doc_id, raw)| RawSearchHit {
            snippet_html: snippets.remove(&doc_id).flatten(),
            doc_id,
            score: (raw / max_score).clamp(0.0, 1.0),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_embeddings_rank_morphologically_related_docs_higher() {
        let embedder = LocalSemanticEmbedder::new();

        let query_vec = embedder.embed("inspecting concrete bridge structures");
        let relevant_vec = embedder.embed(
            "Structural concrete bridge inspection report with rebar exposure findings",
        );
        let unrelated_vec =
            embedder.embed("Quarterly office catering invoice and coffee machine receipt");

        let sim_rel = cosine_similarity(&query_vec, &relevant_vec);
        let sim_unrel = cosine_similarity(&query_vec, &unrelated_vec);
        assert!(
            sim_rel > sim_unrel + 0.25,
            "expected relevant ({sim_rel}) >> unrelated ({sim_unrel})"
        );

        let encoded = encode_vector(&query_vec);
        assert_eq!(encoded.len(), EMBEDDING_DIM * 4);
        let decoded = decode_vector(&encoded);
        assert!((cosine_similarity(&query_vec, &decoded) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn rrf_combines_keyword_and_semantic_rankings() {
        let kw = vec![
            RawSearchHit {
                doc_id: "doc-a".to_string(),
                score: 1.0,
                snippet_html: Some("<b>bridge</b>".to_string()),
            },
            RawSearchHit {
                doc_id: "doc-b".to_string(),
                score: 0.7,
                snippet_html: None,
            },
        ];
        let sem = vec![
            ("doc-b".to_string(), 0.92),
            ("doc-c".to_string(), 0.85),
        ];

        let merged = reciprocal_rank_fusion(&kw, &sem, 10);
        assert_eq!(merged.len(), 3);
        // doc-b appears in both lists so it should rank first
        assert_eq!(merged[0].doc_id, "doc-b");
    }
}
