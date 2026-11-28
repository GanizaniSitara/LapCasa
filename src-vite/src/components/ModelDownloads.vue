<template>
  <section v-if="!prompt || notice" data-settings-section="search-models" :class="prompt ? 'fixed bottom-4 right-4 z-50 max-w-sm rounded-sm p-3 space-y-2.5 bg-base-200 border border-base-content/15 shadow-lg' : 'rounded-sm p-3 space-y-2.5 bg-base-200/50 border border-base-content/15'" :aria-label="prompt ? 'Optional media tools' : 'Model downloads'">
    <template v-if="prompt">
      <h3 class="font-bold text-sm">Optional FFmpeg media tools</h3>
      <p class="text-xs">Some of these files need FFmpeg for previews or playback. Download from Gyan Doshi ({{ size(tool?.total_bytes || 0) }}, GPLv3). Your photos stay on this computer.</p>
      <div v-if="!selected && !busy" class="flex gap-2">
        <button class="btn btn-sm btn-primary" :disabled="!tool" @click="review(tool!)">Review download</button>
        <button class="btn btn-sm" :disabled="!!busy" @click="dismissNotice">Not now</button>
      </div>
    </template>
    <template v-else>
    <h3 class="font-bold uppercase text-[10.5px] tracking-wider text-primary/80">Model downloads</h3>
    <p class="text-xs text-base-content/60">Download only the models you need. Review each provider's terms before downloading. Browsing and ordinary text search work without them.</p>
    <p v-if="loadError" role="alert" class="text-sm text-error">{{ loadError }}</p>
    <div v-for="pack in packs" :key="pack.id" class="flex items-center justify-between gap-3 text-sm" :data-model-pack="pack.id">
      <div class="min-w-0">
        <div>{{ displayLabel(pack) }}</div>
        <div class="text-xs text-base-content/60">{{ pack.installed ? (pack.bundled ? 'Available with this build' : 'Installed') : 'Not installed' }} · {{ size(pack.total_bytes) }}</div>
      </div>
      <button class="btn btn-sm shrink-0" :disabled="!!busy" @click="review(pack)">Review licence</button>
    </div>
    </template>
    <p v-if="busy" class="text-sm" role="status">{{ phase }} · {{ size(received) }} / {{ size(total) }}</p>
    <progress v-if="busy" class="progress progress-primary w-full" :value="received" :max="total || 1"></progress>
    <button v-if="busy" class="btn btn-sm" :disabled="cancelling || phase === 'Installed' || phase === 'Finishing'" @click="cancel">{{ cancelling ? 'Cancelling…' : 'Cancel' }}</button>
    <p v-if="error" role="alert" class="text-sm text-error break-words">{{ error }}</p>
    <p v-if="success" role="status" class="text-sm">{{ success }}</p>

    <dialog ref="dialog" :class="prompt ? 'static m-0 w-full max-h-[65vh] overflow-y-auto bg-transparent text-inherit' : 'modal'" aria-labelledby="model-licence-title" @keydown.stop @keydown.esc.prevent="decline" @cancel="decline" @close="clearReview">
      <div v-if="selected" :class="prompt ? 'space-y-3' : 'modal-box max-w-xl space-y-3'" role="document">
        <h3 id="model-licence-title" class="font-bold">{{ displayLabel(selected) }}{{ selected.id === 'ffmpeg' ? '' : ' models' }} — {{ selected.licence }}</h3>
        <p class="text-sm">{{ selected.purpose }}</p>
        <p class="text-sm">Provider: {{ selected.provider }}<br>Download: {{ size(selected.total_bytes) }}</p>
        <p v-if="selected.restriction" class="text-sm font-semibold text-warning">{{ selected.restriction }}</p>
        <a :href="selected.licence_url" target="_blank" rel="noopener noreferrer" class="link text-sm">Read provider terms</a>
        <pre class="text-xs whitespace-pre-wrap max-h-52 overflow-y-auto border border-base-content/20 rounded p-2" tabindex="0" aria-label="Licence text">{{ selected.licence_text }}</pre>
        <p v-if="selected.unavailable" role="status" class="text-sm">{{ selected.unavailable }}</p>
        <p v-if="selected.installed" class="text-sm">{{ selected.id === 'ffmpeg' ? 'These tools are already available. Nothing needs to be downloaded.' : 'These models are already available. Nothing needs to be downloaded.' }}</p>
        <label v-else class="flex items-start gap-2 text-sm">
          <input v-model="accepted" type="checkbox" class="checkbox checkbox-sm" :disabled="!!selected.unavailable" data-model-terms>
          <span>I have read the terms and my intended use is permitted. Acceptance does not grant rights outside these terms.</span>
        </label>
        <div class="modal-action">
          <button class="btn btn-sm" @click="decline">{{ selected.installed ? 'Close' : 'Decline' }}</button>
          <button v-if="!selected.installed" class="btn btn-sm btn-primary" :disabled="!accepted || !!selected.unavailable" data-model-accept @click="download">Accept and download</button>
        </div>
      </div>
    </dialog>
  </section>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';

const props = defineProps<{ prompt?: boolean }>();
const notice = ref(false);
const tool = ref<Pack>();

type Pack = { id: string; label: string; purpose: string; provider: string; licence: string;
  licence_url: string; licence_text: string; restriction: string; unavailable: string;
  revision: string; total_bytes: number; installed: boolean; bundled: boolean; downloading: boolean };
const packs = ref<Pack[]>([]);
const dialog = ref<HTMLDialogElement>();
const selected = ref<Pack>();
const accepted = ref(false);
const busy = ref('');
let requestId = '';
const cancelling = ref(false);
const phase = ref('Downloading');
const received = ref(0);
const total = ref(0);
const loadError = ref('');
const error = ref('');
const success = ref('');
let disposed = false;
let unlisten: UnlistenFn | undefined;
let stopNeeded: UnlistenFn | undefined;
let stopReady: UnlistenFn | undefined;

function displayLabel(pack: Pack) {
  return ({ search: 'Find photos by description', ocr: 'OCR — text in photos', selection: 'Select subjects for editing' } as Record<string, string>)[pack.id] || pack.label;
}

function size(bytes: number) { return `${(bytes / 1_000_000).toFixed(1)} MB`; }
async function refresh() {
  const [result, media] = await Promise.all([
    props.prompt ? Promise.resolve([]) : invoke<Pack[]>('model_packs'),
    invoke<Pack>('media_tool_status'),
  ]);
  if (!disposed) { tool.value = media; packs.value = [...result, media]; }
}
async function refreshNotice() {
  if (!props.prompt || getCurrentWebviewWindow().label !== 'main') return;
  const needed = await invoke<boolean>('media_tool_notice');
  if (!needed || disposed) return;
  await refresh();
  if (!disposed) notice.value = !tool.value?.installed && !tool.value?.unavailable;
}
async function dismissNotice() {
  try { await invoke('media_tool_dismiss'); notice.value = false; }
  catch (e) { error.value = String(e); }
}
function review(pack: Pack) {
  accepted.value = false;
  selected.value = pack;
  if (props.prompt) dialog.value?.show();
  else dialog.value?.showModal();
}
function clearReview() { selected.value = undefined; accepted.value = false; }
function decline() { dialog.value?.close(); clearReview(); }
async function cancel() {
  if (!busy.value) return;
  cancelling.value = true;
  try {
    const accepted = await invoke<boolean>('model_cancel', { id: busy.value, requestId });
    if (!accepted) { cancelling.value = false; phase.value = 'Finishing'; }
  }
  catch (e) { error.value = String(e); cancelling.value = false; }
}
async function download() {
  const pack = selected.value;
  if (!pack || !accepted.value || pack.unavailable || busy.value || pack.installed) return;
  const revision = pack.revision;
  decline();
  busy.value = pack.id;
  requestId = crypto.randomUUID();
  cancelling.value = false;
  phase.value = 'Downloading';
  received.value = 0;
  total.value = pack.total_bytes;
  error.value = '';
  success.value = '';
  try {
    if (pack.id === 'ffmpeg') await invoke('media_tool_dismiss');
    await invoke('model_download', { id: pack.id, requestId, accepted: true, revision });
    if (!disposed) {
      success.value = `${displayLabel(pack)}${pack.id === 'ffmpeg' ? '' : ' models'} are ready.`;
      if (props.prompt && pack.id === 'ffmpeg') notice.value = false;
    }
  } catch (e) {
    if (!disposed && !String(e).includes('Model download cancelled')) error.value = String(e);
  } finally {
    if (!disposed) {
      busy.value = '';
      cancelling.value = false;
      await refresh().catch(e => { loadError.value = String(e); });
    }
  }
}
onMounted(async () => {
  try {
    const stop = await listen<{ id: string; request_id: string; phase: string; bytes: number; total: number }>('model-download-progress', event => {
      if (event.payload.id !== busy.value || event.payload.request_id !== requestId || disposed) return;
      phase.value = event.payload.phase;
      received.value = event.payload.bytes;
      total.value = event.payload.total;
    });
    if (disposed) { stop(); return; }
    unlisten = stop;
    stopNeeded = await listen('media-tool-needed', () => { void refreshNotice().catch(e => { loadError.value = String(e); }); });
    stopReady = await listen('media-tools-ready', () => { void refresh().catch(e => { loadError.value = String(e); }); });
    await refresh();
    await refreshNotice();
  } catch (e) { if (!disposed) loadError.value = String(e); }
});
onUnmounted(() => {
  disposed = true;
  unlisten?.();
  stopNeeded?.();
  stopReady?.();
  if (busy.value) void invoke('model_cancel', { id: busy.value, requestId }).catch(() => {});
});
</script>
