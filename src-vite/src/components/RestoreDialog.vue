<template>
  <ModalDialog :title="$t('settings.database.restore_dialog_title')" :width="520" :height="420" @cancel="clickCancel">
    <div v-if="prepared" class="flex flex-col flex-1 gap-3 text-sm" role="status">
      <p>Restore prepared. Close and reopen LapCasa to finish.</p>
      <p>Your current catalogue will be saved as a safety copy before the backup is restored. Original photo files are not changed.</p>
    </div>
    <div v-else-if="!parsed" class="flex flex-col items-center justify-center flex-1">
      <button class="t-button-primary" @click="selectFile">{{ $t('settings.database.restore_select_file') }}</button>
    </div>
    <div v-else class="flex flex-col flex-1 min-h-0 overflow-hidden select-none">
      <div class="mb-2 px-1 text-sm text-base-content/70">{{ $t('settings.database.restore_file_info', { path: backupFileName }) }}</div>
      <p class="mb-3 text-sm">Restore the saved catalogue organisation. A safety copy of your current catalogue will be kept. Photo files are not replaced.</p>
      <p v-if="parsed.libraries.length > 1" class="mb-2 text-sm">This older backup contains several catalogues. Choose one to restore.</p>
      <div class="flex-1 overflow-y-auto border border-base-content/5 bg-base-300/30 shadow-sm rounded-box p-1">
        <label v-for="lib in parsed.libraries" :key="lib.name" class="flex items-center gap-2 px-3 py-2.5 text-sm">
          <input v-if="parsed.libraries.length > 1" v-model="selectedName" type="radio" name="restore-catalogue" :value="lib.name" :disabled="isProcessing" />
          <span class="truncate flex-1">{{ lib.name }}</span><span>{{ formatFileSize(lib.dbSize) }}</span>
        </label>
      </div>
    </div>
    <div class="flex justify-end items-center gap-2 shrink-0 pt-2">
      <button class="px-4 py-1.5 rounded-box text-base-content/70 hover:bg-base-100/30 cursor-pointer text-sm" :disabled="isProcessing" @click="clickCancel">{{ prepared ? 'Close' : $t('msgbox.cancel') }}</button>
      <button v-if="!prepared" class="px-4 py-1.5 rounded-box text-sm cursor-pointer bg-primary text-primary-content hover:opacity-90" :disabled="!selectedName || isProcessing" @click="showConfirmation = true">
        {{ isProcessing ? $t('settings.database.restore_restoring') : $t('settings.database.restore') }}
      </button>
    </div>
    <MessageBox v-if="showConfirmation" title="Restore catalogue?"
      message="On the next start, LapCasa will replace the current catalogue organisation with this backup. It will first keep a safety copy of the current catalogue. Original photo files are not changed."
      OkText="Prepare restore" cancelText="Cancel" @ok="doRestore" @cancel="showConfirmation = false" />
  </ModalDialog>
</template>

<script setup lang="ts">
import { ref } from 'vue';
import { open } from '@tauri-apps/plugin-dialog';
import { useI18n } from 'vue-i18n';
import { parseBackupFile, restoreCatalogue } from '@/common/api';
import { formatFileSize } from '@/common/utils';
import { useToast } from '@/common/toast';
import ModalDialog from '@/components/ModalDialog.vue';
import MessageBox from '@/components/MessageBox.vue';

const emit = defineEmits(['done', 'cancel']);
const { t } = useI18n();
const toast = useToast();
const parsed = ref<any>(null);
const backupFileName = ref('');
const backupPath = ref('');
const selectedName = ref('');
const prepared = ref(false);
const isProcessing = ref(false);
const showConfirmation = ref(false);
const clickCancel = () => { if (!isProcessing.value) emit(prepared.value ? 'done' : 'cancel'); };
const selectFile = async () => {
  try {
    const path = await open({ title: t('settings.database.restore_select_file'), filters: [{ name: 'ZIP Archive', extensions: ['zip'] }], multiple: false });
    if (!path || typeof path !== 'string') return;
    const meta = await parseBackupFile(path);
    if (!meta?.libraries?.length) throw new Error('This backup contains no photo catalogue.');
    parsed.value = meta;
    backupPath.value = path;
    backupFileName.value = path.split(/[\\/]/).pop() || path;
    selectedName.value = meta.libraries.length === 1 ? meta.libraries[0].name : '';
  } catch (error: any) { toast.error(error?.message || String(error)); }
};
const doRestore = async () => {
  showConfirmation.value = false;
  if (!selectedName.value || isProcessing.value) return;
  isProcessing.value = true;
  try { await restoreCatalogue(backupPath.value, selectedName.value); prepared.value = true; }
  catch (error: any) { toast.error(error?.message || String(error)); }
  finally { isProcessing.value = false; }
};
</script>
