<script lang="ts">
  import { Bot, X } from "@lucide/svelte";
  export let project: string;
  export let models: { id: string; label: string }[];
  export let preferred: string;
  export let locked: boolean;
  export let submit: (
    name: string,
    description: string,
    model: string,
    build: boolean,
    plan: string,
  ) => void;
  export let manual: () => void;
  let dialog: HTMLDialogElement,
    name = "",
    description = "",
    model = "codex",
    build = false,
    plan = "",
    folder = "";
  export function show(previous?: {
    name: string;
    description: string;
    plan: string;
  }) {
    if (folder !== project) {
      folder = project;
      name = description = plan = "";
    }
    if (previous) {
      name = previous.name;
      description = previous.description;
      plan = previous.plan;
    } else plan = "";
    build = !!previous;
    model =
      build || !models.some((m) => m.id === preferred) ? "codex" : preferred;
    dialog.showModal();
  }
  function start() {
    if (
      !description.trim() ||
      locked ||
      (!build && model !== "codex" && !models.some((m) => m.id === model))
    )
      return;
    dialog.close();
    submit(
      name.trim(),
      description.trim(),
      build ? "codex" : model,
      build,
      plan,
    );
    name = description = plan = "";
  }
</script>

<button onclick={() => show()}><Bot /> New bot</button>
<dialog bind:this={dialog}>
  <div class="row">
    <h2><Bot />New bot</h2>
    <button aria-label="Close" onclick={() => dialog.close()}><X /></button>
  </div>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      start();
    }}
  >
    <label>
      Bot name <span>Optional</span><input
        placeholder="Morning report"
        bind:value={name}
        maxlength="70"
      />
    </label>
    <label>
      What should your bot do?
      <textarea
        required
        rows="5"
        bind:value={description}
        placeholder="Every morning, check my servers and prepare a short report. Highlight anything offline and show me the report before sending it."
      ></textarea>
    </label>
    <p>
      Describe when it runs, what it checks and what you want back. Leave out
      passwords and API keys.
    </p>
    {#if plan}<details>
        <summary>Plan to share with Codex</summary><textarea
          aria-label="Edit plan"
          rows="6"
          bind:value={plan}></textarea>
      </details>{/if}
    <div class="choices">
      <button
        type="button"
        class:chosen={!build}
        aria-pressed={!build}
        onclick={() => (build = false)}
      >
        Plan first
      </button>
      <button
        type="button"
        class:chosen={build}
        aria-pressed={build}
        onclick={() => (build = true)}
      >
        Build now
      </button>
    </div>
    {#if build}
      <strong>Codex · OpenAI</strong>
      <p>
        Codex will receive your description{plan ? " and plan" : ""} and can write
        files in {project || "Relay"}. You decide when to start the bot.
      </p>
    {:else}
      <label>
        Planning model<select bind:value={model}>
          <option value="codex">
            Codex · OpenAI
          </option>{#each models as m}<option value={m.id}>
              {m.label}
            </option>{/each}
        </select>
      </label>
      <p>
        Review a read-only plan in a new tab. You can refine it before building
        with Codex.
      </p>
    {/if}
    {#if locked}<p>
        Wait for the current run to finish before submitting.
      </p>{/if}
    <div class="row">
      <button
        type="button"
        onclick={() => {
          dialog.close();
          manual();
        }}
      >
        Connect existing bot
      </button>
      <button class="primary" disabled={locked || !description.trim()}>
        {build ? "Build with Codex" : "Create plan"}
      </button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(520px, 94vw);
  }
  label {
    display: block;
    font-weight: 600;
    margin: 12px 0;
  }
  textarea,
  input,
  select {
    display: block;
    width: 100%;
    font-weight: 400;
    margin: 7px 0;
  }
  textarea {
    background: #111217;
    border: 1px solid #353642;
    padding: 12px;
    border-radius: 9px;
    resize: vertical;
    line-height: 1.5;
  }
  textarea:focus {
    border-color: #9e8cff;
  }
  .choices {
    display: flex;
    background: #111217;
    border-radius: 10px;
    padding: 4px;
    margin: 16px 0;
  }
  .choices button {
    flex: 1;
    justify-content: center;
  }
  .choices .chosen {
    background: #373053;
    color: #d9d0ff;
  }
  p {
    margin: 8px 0 14px;
  }
  summary {
    cursor: pointer;
    color: #b8afff;
  }
  .row {
    justify-content: space-between;
  }
</style>
