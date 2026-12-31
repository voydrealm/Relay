<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  export let project: string;
  let modal: HTMLDialogElement;
  const fresh = () => ({
    id: crypto.randomUUID(),
    project,
    name: "",
    kind: "Agent",
    engine: "Local",
    host: "",
    target: "",
    args: "",
  });
  type Entry = ReturnType<typeof fresh>;
  let rows: Entry[] = JSON.parse(localStorage.relayRuns || "[]"),
    form = fresh(),
    editing = false,
    problem = "",
    states: Record<string, string> = {},
    working: Record<string, boolean> = {};
  $: list = rows.filter((r) => r.project === project);
  function save(next: Entry[]) {
    localStorage.relayRuns = JSON.stringify(next);
    rows = next;
  }
  function edit(r?: Entry) {
    form = r ? { ...r } : fresh();
    problem = "";
    editing = true;
  }
  function submit() {
    problem = "";
    if (
      !form.name.trim() ||
      !form.target.trim() ||
      (form.engine !== "Local" && !form.host.trim())
    ) {
      problem = "Fill in the name, target and any required host.";
      return;
    }
    if (form.kind === "Sandbox" && form.engine !== "Docker") {
      problem = "Choose a preconfigured Docker container.";
      return;
    }
    if (
      form.engine !== "Local" &&
      rows.some(
        (r) =>
          r.id !== form.id &&
          r.engine === form.engine &&
          r.host === form.host &&
          r.target === form.target,
      )
    ) {
      problem = "That server target is already registered.";
      return;
    }
    save([
      ...rows.filter((r) => r.id !== form.id),
      {
        ...form,
        host: form.engine === "Local" ? "" : form.host,
        args: form.engine === "Local" ? form.args : "",
      },
    ]);
    states[form.id] = "Unchecked";
    editing = false;
  }
  async function control(r: Entry, action: string) {
    if (working[r.id]) return;
    const local = r.engine === "Local";
    if (
      action !== "status" &&
      !confirm(
        action.toUpperCase() +
          " " +
          r.name +
          " on " +
          (local ? "this PC" : r.host) +
          "?\n" +
          r.target +
          (local && action === "start"
            ? "\nRuns with your Windows permissions, without isolation."
            : ""),
      )
    )
      return;
    working[r.id] = true;
    try {
      const call = (op: string) =>
        invoke<string>(local ? "process_control" : "service_control", {
          ...r,
          folder: r.project,
          args: r.args ? r.args.split("\n") : [],
          action: op,
        });
      states[r.id] = await call(action);
      if (!local && action !== "status") states[r.id] = await call("status");
    } catch (e) {
      states[r.id] = String(e);
    } finally {
      working[r.id] = false;
    }
  }
  function refresh() {
    for (const r of list) control(r, "status");
  }
  onMount(() => {
    const timer = setInterval(() => {
      for (const r of rows)
        if (r.engine === "Local" && states[r.id]?.startsWith("Running"))
          control(r, "status");
    }, 3000);
    return () => clearInterval(timer);
  });

  let peers: { name: string; ip: string; online: boolean; os: string }[] = [],
    network = "",
    pending = false;
  async function discover() {
    pending = true;
    network = "Reading Tailscale...";
    try {
      peers = await invoke("peers");
      network = peers.length ? "" : "No Tailscale peers found";
    } catch (e) {
      network = String(e);
    } finally {
      pending = false;
    }
  }
  export function show(networkFirst = false) {
    editing = false;
    modal.showModal();
    for (const r of list) if (r.engine === "Local") control(r, "status");
    if (networkFirst) discover();
  }
  export function newBot(name = "", target = "") {
    edit({ ...fresh(), kind: "Bot", name, target });
    modal.showModal();
  }
  $: creatingBot =
    editing && form.kind === "Bot" && !rows.some((r) => r.id === form.id);
</script>

<dialog bind:this={modal}>
  <div class="row">
    <h2>{creatingBot ? "New bot" : "Instances"}</h2>
    <button onclick={() => modal.close()}>Close</button>
  </div>
  <p>{project || "Relay"} · {list.length} configured</p>
  <button disabled={pending} onclick={discover}>
    Tailscale - Refresh devices
  </button>
  {#if network}<p>{network}</p>{/if}
  {#each peers as peer}
    <button
      class="connection"
      onclick={() => {
        if (!editing) edit();
        if (form.engine === "Local") form.engine = "Docker";
        form.host = peer.ip;
      }}
    >
      {peer.name}
      <span>{peer.ip} - {peer.os} - {peer.online ? "Online" : "Offline"}</span>
    </button>
  {/each}
  {#if editing}
    <input
      bind:value={form.name}
      placeholder={creatingBot ? "Bot name" : "Instance name"}
    />
    <select
      aria-label="Type"
      bind:value={form.kind}
      onchange={(e) => {
        if (e.currentTarget.value === "Sandbox") form.engine = "Docker";
      }}
    >
      {#each ["Agent", "Bot", "Harness", "Sandbox"] as kind}<option>
          {kind}
        </option>{/each}
    </select>
    <select aria-label="Runtime" bind:value={form.engine}>
      <option value="Local" disabled={form.kind === "Sandbox"}>
        This PC · Python or Node
      </option><option value="Docker">SSH · Docker container</option><option
        value="systemd"
        disabled={form.kind === "Sandbox"}
      >
        SSH · systemd user service
      </option>
    </select>
    {#if form.engine === "Local"}
      <input
        bind:value={form.target}
        placeholder="Project script · bots/worker.py"
      />
      <textarea
        bind:value={form.args}
        placeholder="Arguments, one per line. No secrets."></textarea>
      <p>
        Use a foreground script. Stop terminates the direct process only. Output
        is discarded. Stop before exiting Relay to avoid losing control.
      </p>
    {:else}
      <input
        bind:value={form.host}
        placeholder="Trusted SSH alias or hostname"
      />
      <input
        bind:value={form.target}
        placeholder={form.engine === "Docker"
          ? "Existing container name"
          : "User service name"}
      />
      <p>
        Uses Windows SSH with an existing trusted host and key. Container
        isolation depends on its server configuration.
      </p>
    {/if}
    {#if problem}<p class="error">{problem}</p>{/if}
    <div class="row">
      <button onclick={() => (editing = false)}>Cancel</button><button
        class="primary"
        onclick={submit}
      >
        {creatingBot ? "Save bot" : "Save instance"}
      </button>
    </div>
  {:else}
    <div class="row">
      <button onclick={refresh}>Refresh status</button><button
        class="primary"
        onclick={() => edit()}
      >
        Add instance
      </button>
    </div>
    {#each list as r (r.id)}
      {@const running =
        ["running", "active"].includes(states[r.id]) ||
        states[r.id]?.startsWith("Running")}
      <hr />
      <strong>{r.name}</strong> · {r.kind}
      <p>{r.host || "This PC"} / {r.target}</p>
      <div class="trace">
        {working[r.id] ? "Checking…" : states[r.id] || "Unchecked"}
      </div>
      <div class="row">
        <button
          disabled={working[r.id] || running}
          onclick={() => control(r, "start")}
        >
          {r.kind === "Harness" ? "Run" : "Start"}
        </button>
        <button
          disabled={working[r.id] || !running}
          onclick={() => control(r, "stop")}
        >
          Stop
        </button>
        <button disabled={working[r.id] || running} onclick={() => edit(r)}>
          Edit
        </button>
        {#if r.engine === "Local"}<button
            onclick={() =>
              edit({ ...r, id: crypto.randomUUID(), name: r.name + " copy" })}
          >
            Clone
          </button>{/if}
        <button
          disabled={working[r.id] || running}
          onclick={() => {
            if (confirm("Forget this entry without stopping any process?"))
              save(rows.filter((x) => x.id !== r.id));
          }}
        >
          Forget
        </button>
      </div>
    {:else}<p>
        Add a bot, agent, test harness or existing sandbox for this project.
      </p>{/each}
  {/if}
</dialog>

<style>
  dialog {
    width: min(590px, 94vw);
    overflow-wrap: anywhere;
  }
  textarea {
    background: #111217;
    padding: 12px;
    border-radius: 9px;
  }
  strong {
    display: inline-block;
    margin-top: 8px;
  }
</style>
