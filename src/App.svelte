<script lang="ts">
  import Main from "./windows/Main.svelte";
  import Prompter from "./windows/Prompter.svelte";
  import Recorder from "./windows/Recorder.svelte";
  let { route }: { route: string } = $props();
</script>

{#if route === "prompter"}
  <Prompter />
{:else if route === "recorder"}
  <Recorder />
{:else}
  <Main />
{/if}
