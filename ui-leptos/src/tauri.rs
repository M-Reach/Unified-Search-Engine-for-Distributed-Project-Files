use serde::de::DeserializeOwned;
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "dialog"])]
    async fn open(options: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "opener"])]
    async fn openPath(path: &str) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "opener"])]
    async fn openUrl(url: &str) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "opener"])]
    async fn revealItemInDir(path: &str) -> Result<JsValue, JsValue>;
}

pub async fn tauri_invoke<A: Serialize, R: DeserializeOwned>(
    cmd: &str,
    args: &A,
) -> Result<R, String> {
    let js_args = serde_wasm_bindgen::to_value(args).map_err(|e| e.to_string())?;
    let res = invoke(cmd, js_args)
        .await
        .map_err(|e| js_error_to_string(e))?;
    serde_wasm_bindgen::from_value(res).map_err(|e| format!("deserialize {cmd}: {e}"))
}

pub async fn tauri_invoke_no_args<R: DeserializeOwned>(cmd: &str) -> Result<R, String> {
    let empty = js_sys::Object::new();
    let res = invoke(cmd, empty.into())
        .await
        .map_err(|e| js_error_to_string(e))?;
    serde_wasm_bindgen::from_value(res).map_err(|e| format!("deserialize {cmd}: {e}"))
}

pub async fn pick_directory() -> Result<Option<String>, String> {
    #[derive(Serialize)]
    struct DialogOpts<'a> {
        directory: bool,
        multiple: bool,
        title: &'a str,
    }
    let opts = serde_wasm_bindgen::to_value(&DialogOpts {
        directory: true,
        multiple: false,
        title: "Select a project folder to index",
    })
    .map_err(|e| e.to_string())?;
    let res = open(opts).await.map_err(js_error_to_string)?;
    if res.is_null() || res.is_undefined() {
        Ok(None)
    } else {
        Ok(res.as_string())
    }
}

pub async fn open_local_path(path: &str) -> Result<(), String> {
    openPath(path).await.map(|_| ()).map_err(js_error_to_string)
}

pub async fn open_external_url(url: &str) -> Result<(), String> {
    openUrl(url).await.map(|_| ()).map_err(js_error_to_string)
}

pub async fn reveal_in_explorer(path: &str) -> Result<(), String> {
    revealItemInDir(path)
        .await
        .map(|_| ())
        .map_err(js_error_to_string)
}

fn js_error_to_string(err: JsValue) -> String {
    err.as_string()
        .or_else(|| js_sys::JSON::stringify(&err).ok().and_then(|s| s.as_string()))
        .unwrap_or_else(|| "Unknown Tauri IPC error".to_string())
}
