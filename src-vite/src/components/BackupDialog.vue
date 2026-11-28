<template>
  <ModalDialog :title="$t('settings.database.backup_dialog_title')" :width="500" :height="380" @cancel="clickCancel">
    <div class="flex flex-col flex-1 min-h-0 overflow-hidden select-none">
      <p class="text-sm text-base-content/70">Back up your photo catalogue, including People, albums, tags, ratings and saved edits.</p>
      <p class="mt-3 text-sm text-base-content/50">Original photos and videos are not included. Keep a separate backup of your photo folders.</p>
      <p class="mt-3 text-sm text-base-content/50">{{ $t('settings.database.backup_estimated_size', { size: formatFileSize(estimatedSize) }) }}</p>
    </div>
    <div class="flex justify-end items-center gap-2 shrink-0 pt-4">
      <button class="px-4 py-1.5 rounded-box text-base-content/70 hover:bg-base-100/30 cursor-pointer text-sm" :disabled="isProcessing" @click="clickCancel">{{ $t('msgbox.cancel') }}</button>
      <button class="px-4 py-1.5 rounded-box text-sm cursor-pointer bg-primary text-primary-content hover:opacity-90" :disabled="isProcessing" @click="doBackup">
        {{ isProcessing ? $t('settings.database.backup_creating') : $t('settings.database.backup') }}
      </button>
    </div>
  </ModalDialog>
</template>

<script setup lang="ts">
import { ref } from 'vue';
import { save } from '@tauri-apps/plugin-dialog';
import { useI18n } from 'vue-i18n';
import { backupCatalogue, getDbStorageInfo } from '@/common/api';
import { formatFileSize } from '@/common/utils';
import { useToast } from '@/common/toast';
import ModalDialog from '@/components/ModalDialog.vue';

const emit = defineEmits(['done', 'cancel']);
const { t } = useI18n();
const toast = useToast();
const isProcessing = ref(false);
const estimatedSize = ref(0);
getDbStorageInfo().then(info => { estimatedSize.value = Number(info?.[0]?.dbFileSize || 0); });
const clickCancel = () => { if (!isProcessing.value) emit('cancel'); };
const doBackup = async () => {
  if (isProcessing.value) return;
  isProcessing.value = true;
  try {
    const destPath = await save({ title: t('settings.database.backup_dialog_title'),
      defaultPath: `LapCasa-backup-${new Date().toISOString().slice(0, 10)}.zip`,
      filters: [{ name: 'ZIP Archive', extensions: ['zip'] }] });
    if (!destPath) return;
    const result = await backupCatalogue(destPath);
    toast.success(t('settings.database.backup_success', { path: result.filePath, size: formatFileSize(result.fileSize) }));
    emit('done');
  } catch (error: any) { toast.error(error?.message || String(error)); }
  finally { isProcessing.value = false; }
};
</script>
