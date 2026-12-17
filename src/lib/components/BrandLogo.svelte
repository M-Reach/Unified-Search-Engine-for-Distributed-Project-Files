<script lang="ts">
  interface Props {
    size?: "sm" | "md" | "lg";
  }

  let { size = "md" }: Props = $props();

  const dimensions = $derived(
    size === "sm" ? "h-6 w-6 rounded-md" : size === "lg" ? "h-11 w-11 rounded-xl" : "h-7 w-7 rounded-lg"
  );
  const svgSize = $derived(
    size === "sm" ? "h-3.5 w-3.5" : size === "lg" ? "h-6 w-6" : "h-4 w-4"
  );
</script>

<div
  class="inline-flex shrink-0 items-center justify-center bg-gradient-to-br from-indigo-600 via-blue-600 to-sky-500 text-white shadow-sm ring-1 ring-inset ring-white/20 {dimensions}"
  aria-hidden="true"
>
  <svg viewBox="0 0 24 24" fill="none" class={svgSize} xmlns="http://www.w3.org/2000/svg">
    <!-- Distributed layers + search lens mark -->
    <path
      d="M4.5 7.5L12 3.5L19.5 7.5L12 11.5L4.5 7.5Z"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linejoin="round"
    />
    <path
      d="M4.5 12L10.5 15.2"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
    />
    <circle cx="15.5" cy="15.5" r="3.5" stroke="currentColor" stroke-width="1.8" />
    <path
      d="M18.2 18.2L20.5 20.5"
      stroke="currentColor"
      stroke-width="1.9"
      stroke-linecap="round"
    />
  </svg>
</div>
