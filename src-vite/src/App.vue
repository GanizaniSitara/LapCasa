<template>
  <div v-if="!isReady" class="w-screen h-screen flex items-center justify-center bg-base-300">
    <span class="loading loading-spinner loading-lg text-primary app-loading-delayed"></span>
  </div>
  <template v-else>
    <router-view />
    <ToastContainer />
    <GpuAcceleration prompt />
    <ModelDownloads prompt />
  </template>
</template>
 
<script setup>
import { ref, watch, onMounted, onUnmounted, nextTick } from 'vue';
import { emit } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { restoreStateCurrent, StateFlags } from '@tauri-apps/plugin-window-state';
import { useConfigStore } from '@/stores/configStore';
import { SIDEBAR, LIB_ITEM } from '@/common/constants';
import { useLibraryStore } from '@/stores/libraryStore';
import { useUIStore } from '@/stores/uiStore';
import { clearIndexRecoveryInfo, getAppConfig } from '@/common/api';
import { isMac, setTheme, SCALE_VALUES, isEditableTarget } from '@/common/utils';
import { matchesShortcut } from '@/common/shortcuts';
import ToastContainer from '@/components/ToastContainer.vue';
import GpuAcceleration from '@/components/GpuAcceleration.vue';
import ModelDownloads from '@/components/ModelDownloads.vue';

const libConfig = useLibraryStore();
const isReady = ref(false);
const config = useConfigStore();
const uiStore = useUIStore();
let unlistenMainCloseRequested = null;
let isHandlingMainClose = false;

let librarySaveTimer = null;
watch(() => {
  const { index, ...state } = libConfig.$state;
  return [state, index.status, index.albumQueue, index.pausedAlbumIds, index.albumName];
}, () => {
  if (libConfig._initialized) {
    clearTimeout(librarySaveTimer);
    librarySaveTimer = setTimeout(() => libConfig.save(), 1000);
  }
}, { deep: true });

watch(
  () => Number(config.settings.scale || 1),
  (newScale) => {
    const win = getCurrentWebviewWindow();
    if (win.label === 'main') {
      applyMainWindowScale(newScale);
    }
  }
);

onMounted(async () => {
  const win = getCurrentWebviewWindow();
  if (win.label === 'main') {
    uiStore.startupPresented = false;
    window.addEventListener('keydown', handleKeyDown, { capture: true });
    applyMainWindowScale(Number(config.settings.scale || 1));
    if (import.meta.env.PROD) {
      window.addEventListener('contextmenu', handleContextMenu);
    }
    if (typeof win.onCloseRequested === 'function') {
      unlistenMainCloseRequested = await win.onCloseRequested(async (event) => {
        if (isHandlingMainClose) return;
        isHandlingMainClose = true;

        try {
          event.preventDefault();

          if (isMac) {
            // macOS convention: close hides the window; the app stays alive and
            // can be reopened from the Dock. Quitting still uses the native menu.
            await win.hide();
            return;
          }

          try {
            if (libConfig._initialized) {
              // Mark scanning as paused so it won't auto-resume on restart
              if (libConfig.index.status === 1) {
                libConfig.index.status = 2;
              }
              // Normal close → clear recovery trace (crash leaves it intact)
              await clearIndexRecoveryInfo();
              await uiStore.flushFolderPosition?.();
              await libConfig.save();
            }
          } finally {
            await win.close();
          }
        } finally {
          isHandlingMainClose = false;
        }
      });
    } else {
      unlistenMainCloseRequested = await win.listen('tauri://close-requested', async () => {
        if (isMac) {
          await win.hide();
        } else if (libConfig._initialized) {
          // Mark scanning as paused so it won't auto-resume on restart
          if (libConfig.index.status === 1) {
            libConfig.index.status = 2;
          }
          await clearIndexRecoveryInfo();
          await uiStore.flushFolderPosition?.();
          await libConfig.save();
        }
      });
    }
  }

  setTheme(config.settings.appearance, 
    config.settings.appearance === 0 ? config.settings.lightTheme : config.settings.darkTheme);

  // Initialize library state from backend
  try {
    if (win.label === 'main') {
      await invoke('startup_library_loading').catch(error => console.error('[App] Startup status:', error));
    }
    const appConfig = await getAppConfig();
    config.settings.processLibraryInBackground = appConfig?.process_library_in_background === true;
    await libConfig.init();
  } catch (error) {
    console.error('[App] Library initialization failed:', error);
    // Continue anyway - user can retry from UI
  } finally {
    if (win.label === 'main') {
      config.main.sidebarIndex = SIDEBAR.ALBUM;
      libConfig.activePane = 'main';
      libConfig.library.item = LIB_ITEM.ALL;
    }
    // Restore normal geometry before mounting; presentation flags wait for positioned content.
    if (win.label === 'main') {
      try {
        await restoreStateCurrent(StateFlags.ALL & ~(StateFlags.VISIBLE | StateFlags.MAXIMIZED | StateFlags.FULLSCREEN));
      } catch (error) {
        console.error('[App] Window state restoration failed:', error);
      }
      await invoke('startup_library_loading', { stage: 'preparing' }).catch(error => console.error('[App] Startup status:', error));
    }
    isReady.value = true;
    // Show window after everything is loaded (main window only)
    if (win.label === 'main') {
      await nextTick();
      // Settings are ready before Content's asynchronous query and initial jump.
      // Keep the existing splash until the first destination is in place.
      if (libConfig._initialized && !uiStore.startupContentReady) {
        await new Promise(resolve => {
          const stop = watch(() => uiStore.startupContentReady, ready => {
            if (ready) { stop(); resolve(); }
          });
        });
      }
      await nextTick();
      await invoke('startup_library_loading', { stage: 'presenting' }).catch(error => console.error('[App] Startup status:', error));
      try {
        // Maximizing/fullscreen can make a hidden window visible on Windows.
        await restoreStateCurrent(StateFlags.MAXIMIZED | StateFlags.FULLSCREEN);
      } catch (error) {
        console.error('[App] Window presentation restoration failed:', error);
      }
      await win.show();
      await win.unminimize();
      // Keep the independent startup card until the main view has painted.
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      await invoke('startup_finished').catch(error => console.error('[App] Startup handoff:', error));
      uiStore.startupPresented = true;
    }
  }
});

onUnmounted(async () => {
  const win = getCurrentWebviewWindow();
  if (win.label === 'main') {
    window.removeEventListener('keydown', handleKeyDown, { capture: true });
    document.documentElement.style.fontSize = '';
    if (import.meta.env.PROD) {
      window.removeEventListener('contextmenu', handleContextMenu);
    }
  }
  unlistenMainCloseRequested?.();
  unlistenMainCloseRequested = null;
});

const handleKeyDown = (event) => {
  if (isEditableTarget(event.target)) return;
  if (handleMainWindowScaleShortcut(event)) {
    return;
  }

  if (!isMac && matchesShortcut('app.preferences', event)) {
    event.preventDefault();
    event.stopPropagation();
    emit('app-open-preferences');
    return;
  }

  // Modal handlers keep their own keys; text controls are excluded above.
  const uiStore = useUIStore();
  if (uiStore.isInputActive('MessageBox') || uiStore.isInputActive('FileInfo-rename')) return;

  emit('global-keydown', {
    key: event.key,
    code: event.code,
    altKey: event.altKey,
    ctrlKey: event.ctrlKey,
    metaKey: event.metaKey,
    shiftKey: event.shiftKey,
  });
};

function normalizeScale(value) {
  return SCALE_VALUES.find((item) => item === Number(value)) ?? 1;
}

function applyMainWindowScale(scale) {
  const normalizedScale = normalizeScale(scale);
  document.documentElement.style.fontSize = `${normalizedScale * 16}px`;
}

function handleMainWindowScaleShortcut(event) {
  const win = getCurrentWebviewWindow();
  if (win.label !== 'main') return false;

  const isScaleUp = matchesShortcut('app.scale.increase', event);
  const isScaleDown = matchesShortcut('app.scale.decrease', event);
  const isScaleReset = matchesShortcut('app.scale.reset', event);

  if (!isScaleUp && !isScaleDown && !isScaleReset) return false;

  event.preventDefault();
  event.stopPropagation();

  const currentScale = normalizeScale(config.settings.scale || 1);
  const currentIndex = SCALE_VALUES.indexOf(currentScale);
  let nextScale = currentScale;

  if (isScaleReset) {
    nextScale = 1;
  } else if (isScaleUp) {
    nextScale = SCALE_VALUES[Math.min(currentIndex + 1, SCALE_VALUES.length - 1)];
  } else if (isScaleDown) {
    nextScale = SCALE_VALUES[Math.max(currentIndex - 1, 0)];
  }

  if (nextScale !== currentScale) {
    config.setScale(nextScale);
  }
  applyMainWindowScale(nextScale);
  return true;
}

const handleContextMenu = (e) => {
  e.preventDefault();
};

</script>

<style scoped>
.app-loading-delayed {
  opacity: 0;
  animation: appLoadingShow 0s linear 0.5s forwards;
}

@keyframes appLoadingShow {
  to {
    opacity: 1;
  }
}
</style>
