<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  let data:
      | {
          cpu: number | null;
          ram: number;
          available: number;
          gpu: number | null;
          npu: number | null;
        }
      | undefined,
    failed = false;
  const gb = (n: number) => (n / 1073741824).toFixed(1);
  onMount(() => {
    let pending = false;
    async function sample() {
      if (document.hidden || pending) return;
      pending = true;
      try {
        data = await invoke("resources");
        failed = false;
      } catch {
        failed = true;
      } finally {
        pending = false;
      }
    }
    sample();
    const timer = setInterval(sample, 2000);
    return () => clearInterval(timer);
  });

  type WindowUsage = { used: number; minutes: number; reset: number };
  let usage: { at: string; windows: WindowUsage[] } | null = null,
    now = Date.now(),
    loaded = false;
  function localTime(time: number) {
    return new Date(time).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "numeric",
      minute: "2-digit",
    });
  }
  onMount(() => {
    let pending = false;
    async function poll() {
      if (document.hidden || pending) return;
      pending = true;
      try {
        usage = await invoke("codex_usage");
      } catch {
        usage = null;
      } finally {
        loaded = true;
        now = Date.now();
        pending = false;
      }
    }
    poll();
    const timer = setInterval(poll, 30000);
    return () => clearInterval(timer);
  });
</script>

<div class="meters">
  <strong>This PC</strong>
  {#if failed}<p>Local readings unavailable</p>
  {:else if data}
    <label>
      CPU<span>
        {data.cpu === null ? "Sampling" : Math.round(data.cpu) + "%"}
      </span>
    </label>
    <meter min="0" max="100" value={data.cpu ?? 0}></meter>
    <label>
      Memory<span>{gb(data.ram - data.available)} / {gb(data.ram)} GiB</span>
    </label>
    <meter min="0" max={data.ram} value={data.ram - data.available}></meter>
    {#each [["GPU", data.gpu], ["NPU", data.npu]] as [name, value]}
      <label title="Busiest detected engine">
        <span>
          {typeof value === "number" ? value.toFixed(1) + "%" : "Unavailable"}
        </span>{name}
      </label>
      <meter min="0" max="100" value={Number(value) || 0}></meter>
    {/each}
  {/if}
</div>

<div class="meters codex">
  <strong>Codex usage</strong>
  {#if usage}
    {#each usage.windows as w}
      {@const expired = w.reset * 1000 <= now}
      <label>
        {w.minutes === 10080
          ? "Weekly"
          : w.minutes % 60 === 0
            ? w.minutes / 60 + " hours"
            : w.minutes + " min"}<span>
          {expired ? "Awaiting update" : w.used + "% used"}
        </span>
      </label>
      {#if !expired}<meter
          class:high={w.used >= 90}
          min="0"
          max="100"
          value={w.used}
        ></meter>
        <div class="stamp">Resets {localTime(w.reset * 1000)}</div>{/if}
    {/each}
    <p class="stamp">Last reported {localTime(Date.parse(usage.at))}</p>
  {:else}<p class="stamp">
      {loaded ? "No recent Codex usage available" : "Checking usage..."}
    </p>{/if}
</div>

<style>
  .codex {
    margin-top: 10px;
  }
  .stamp {
    font-size: 11px;
    color: var(--muted);
    margin-top: 5px;
  }
  meter.high::-webkit-meter-optimum-value {
    background: #ffac68;
  }

  .meters {
    border-bottom: 1px solid var(--line);
    padding: 6px 0 14px;
  }
  label {
    display: block;
    margin-top: 12px;
    font-size: 12px;
  }
  span {
    float: right;
    font-variant-numeric: tabular-nums;
  }
  meter {
    display: block;
    width: 100%;
    height: 12px;
  }
  meter::-webkit-meter-bar {
    border: 0;
    background: #30323e;
  }
  meter::-webkit-meter-optimum-value {
    background: #9e8cff;
  }
</style>
