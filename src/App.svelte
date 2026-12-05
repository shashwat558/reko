<script lang="ts">
  import Main from "./windows/Main.svelte";
  import Prompter from "./windows/Prompter.svelte";
  let { route }: { route: string } = $props();
</script>

{#if route === "prompter"}
  <Prompter />
{:else}
  <Main />
{/if}
