<template>
  <div
    ref="containerRef"
    class="group relative shrink-0 transition-all duration-200"
    :class="[
      alwaysExpanded ? 'w-full min-w-0' : isExpanded ? 'min-w-[14rem] max-w-md w-auto' : 'w-8',
    ]"
  >
    <!-- Search Bar Capsule / Container -->
    <div
      class="flex items-center min-h-[28px] h-7 px-1.5 rounded border transition-colors duration-150 cursor-text select-none"
      :class="[
        isFocused
          ? 'border-primary/80 bg-base-100 shadow-xs'
          : (tokens.length > 0 || inputValue.length > 0)
            ? 'border-base-content/20 bg-base-100/60 hover:border-base-content/40'
            : 'border-transparent hover:bg-base-100/40 justify-center'
      ]"
      @click="focusInput"
    >
      <!-- Search Icon -->
      <IconSearch
        class="w-3.5 h-3.5 shrink-0 transition-colors cursor-pointer"
        :class="[
          isFocused ? 'text-primary' : 'text-base-content/40 group-hover:text-base-content/80',
          isExpanded ? 'mr-1' : ''
        ]"
        @click.stop="focusInput"
      />

      <!-- Active Chips list -->
      <div
        v-if="isExpanded && tokens.length > 0"
        class="flex items-center gap-1 min-w-0 flex-nowrap overflow-x-auto no-scrollbar max-w-[65%] mr-1"
      >
        <div
          v-for="(token, index) in tokens"
          :key="`${token.type}-${token.value}-${index}`"
          class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[11px] leading-tight select-none border shrink-0 transition-all"
          :class="getChipClass(token.type)"
        >
          <span class="font-medium opacity-70 shrink-0">{{ getChipLabel(token.type) }}:</span>
          <span class="font-semibold truncate max-w-[90px]">{{ token.type === 'scope' ? getChipLabel(token.value) : token.value }}</span>
          <button
            type="button"
            class="ml-0.5 rounded-full hover:bg-base-content/20 p-0.5 text-base-content/50 hover:text-base-content cursor-pointer transition-colors"
            :title="`Remove ${token.value}`"
            @click.stop="removeToken(index)"
          >
            <IconClose class="w-2.5 h-2.5" />
          </button>
        </div>
      </div>

      <!-- Input element -->
      <input
        v-show="isExpanded"
        ref="searchInputRef"
        tabindex="0"
        type="text"
        aria-label="Search photos"
        role="combobox"
        :aria-expanded="showDropdown && facetOptions.length > 0"
        v-model="inputValue"
        maxlength="255"
        :placeholder="tokens.length === 0 ? $t('search.image_search_placeholder') : '+ filter...'"
        class="flex-1 min-w-[50px] bg-transparent border-none outline-none focus:outline-none focus:ring-0 text-xs p-0 text-base-content placeholder-base-content/30 cursor-text h-full"
        @focus="handleFocus"
        @blur="handleBlur"
        @input="handleInput"
        @keydown="handleInputKeyDown"
      />

      <!-- Cancel / Clear button -->
      <button
        v-if="isExpanded && (tokens.length > 0 || inputValue.length > 0)"
        type="button"
        class="ml-1 p-0.5 rounded text-base-content/40 hover:text-base-content hover:bg-base-content/10 cursor-pointer shrink-0 transition-colors"
        title="Clear search"
        @click.stop="clickCancel"
      >
        <IconClose class="w-3.5 h-3.5" />
      </button>
    </div>

    <!-- Dropdown underneath input -->
    <div
      v-if="showDropdown && facetOptions.length > 0"
      role="listbox"
      class="absolute left-0 right-0 top-full mt-1 z-50 bg-base-100 border border-base-content/15 rounded shadow-xl py-0.5 overflow-hidden text-xs"
    >
      <div
        v-for="(option, idx) in facetOptions"
        role="option"
        :aria-selected="selectedIndex === idx"
        :key="option.type"
        class="flex items-center gap-1.5 px-2 py-1 cursor-pointer select-none transition-colors"
        :class="[
          selectedIndex === idx
            ? 'bg-primary/20 text-primary font-medium'
            : 'hover:bg-base-200/80 text-base-content/80'
        ]"
        @mousedown.prevent="selectFacet(option)"
        @mouseenter="selectedIndex = idx"
      >
        <span class="font-medium shrink-0">{{ option.label }}:</span>
        <span class="truncate font-semibold text-base-content">"{{ option.value }}"</span>
        <span v-if="option.type !== 'all'" class="ml-auto tabular-nums text-base-content/50">{{ categoryCounts?.[option.type === 'text' ? 'ocr' : option.type] ?? (countsFailed ? '—' : '…') }}</span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick, getCurrentInstance, type PropType } from 'vue';
import { IconClose, IconSearch } from '@/common/icons';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { cancelPlainSearch, submitPlainSearch } from '@/common/plainSearch';
import { useUIStore } from '@/stores/uiStore';
import { config } from '@/common/config';
import { normalizeSearchFilters } from '@/common/searchFilters';

export interface SearchToken {
  type: 'person' | 'tag' | 'object' | 'text' | 'ocr' | 'raw' | string;
  value: string;
}

interface FacetOption {
  type: 'all' | 'person' | 'tag' | 'object' | 'scene' | 'text';
  label: string;
  value: string;
}

const props = defineProps({
  alwaysExpanded: {
    type: Boolean,
    default: false,
  },
  modelValue: {
    type: String,
    default: '',
  },
  initialTokens: {
    type: Array as PropType<SearchToken[]>,
    default: () => [],
  },
});

const emit = defineEmits([
  'update:modelValue',
  'search-tokens',
  'search',
]);

const uiStore = useUIStore();
const inputHandler = `SearchBox:${getCurrentInstance()!.uid}`;

const containerRef = ref<HTMLElement | null>(null);
const searchInputRef = ref<HTMLInputElement | null>(null);

const inputValue = ref(props.modelValue || '');
const tokens = ref<SearchToken[]>(props.initialTokens ? [...props.initialTokens] : []);
const isFocused = ref(false);
const showDropdown = ref(false);
const selectedIndex = ref(-1);
const categoryCounts = ref<Record<string, number> | null>(null);
const countsFailed = ref(false);
let countRevision = 0;
let countTimer: ReturnType<typeof setTimeout> | null = null;

watch([inputValue, tokens, () => config.search.fileType], () => {
  const revision = ++countRevision;
  if (countTimer) clearTimeout(countTimer);
  categoryCounts.value = null;
  countsFailed.value = false;
  if (!inputValue.value.trim()) return;
  countTimer = setTimeout(async () => {
    try {
      const filters = normalizeSearchFilters(tokens.value);
      if (filters === null) { countsFailed.value = true; return; }
      const counts = await invoke<Record<string, number>>('search_categories', {
        query: inputValue.value.trim(), filters,
        fileType: Number(config.search.fileType || 0),
      });
      if (revision === countRevision) categoryCounts.value = counts;
    } catch {
      if (revision === countRevision) countsFailed.value = true;
    }
  }, 250);
}, { deep: true });

let unlistenKeydown: () => void;
let lastSubmitTime = 0;

const isExpanded = computed(() => {
  return props.alwaysExpanded || isFocused.value || tokens.value.length > 0 || inputValue.value.length > 0;
});

const facetOptions = computed<FacetOption[]>(() => {
  const query = inputValue.value.trim();
  if (!query) return [];
  return [
    { type: 'all', label: 'Search everything', value: query },
    { type: 'person', label: 'Person', value: query },
    { type: 'tag', label: 'Tag', value: query },
    { type: 'object', label: 'Object', value: query },
    { type: 'scene', label: 'Scene', value: query },
    { type: 'text', label: 'Text (OCR)', value: query },
  ];
});

watch(() => props.modelValue, (newVal) => {
  if (newVal !== undefined && newVal !== inputValue.value) {
    inputValue.value = newVal || '';
  }
});

watch(() => props.initialTokens, (newTokens) => {
  if (newTokens) {
    tokens.value = [...newTokens];
  }
});

watch(inputValue, (newVal) => {
  if (newVal && newVal.trim().length > 0 && isFocused.value) {
    showDropdown.value = true;
    selectedIndex.value = -1;
  } else {
    showDropdown.value = false;
    selectedIndex.value = -1;
  }
});

onMounted(async () => {
  unlistenKeydown = await listen('global-keydown', handleGlobalKeyDown);
  document.addEventListener('pointerdown', handleClickOutside);
});

onUnmounted(() => {
  ++countRevision;
  if (countTimer) clearTimeout(countTimer);
  if (typingTimer) clearTimeout(typingTimer);
  uiStore.removeInputHandler(inputHandler);
  if (unlistenKeydown) {
    unlistenKeydown();
  }
  document.removeEventListener('pointerdown', handleClickOutside);
});

const handleClickOutside = (event: MouseEvent) => {
  if (containerRef.value && !containerRef.value.contains(event.target as Node)) {
    showDropdown.value = false;
  }
};

const getChipClass = (type: string) => {
  switch (type) {
    case 'person':
      return 'bg-sky-500/15 text-sky-700 dark:text-sky-300 border-sky-500/30';
    case 'tag':
      return 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/30';
    case 'object':
    case 'scene':
      return 'bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/30';
    case 'text':
    case 'ocr':
      return 'bg-sky-500/15 text-sky-700 dark:text-sky-300 border-sky-500/30';
    case 'raw':
    default:
      return 'bg-base-200 text-base-content border-base-content/20';
  }
};

const getChipLabel = (type: string) => {
  switch (type) {
    case 'scope': return 'Match';
    case 'person': return 'Person';
    case 'tag': return 'Tag';
    case 'object': return 'Object';
    case 'scene': return 'Scene';
    case 'text':
    case 'ocr': return 'Text (OCR)';
    case 'raw': return 'Raw';
    default: return type;
  }
};

const focusInput = () => {
  isFocused.value = true;
  nextTick(() => {
    searchInputRef.value?.focus();
  });
};

const handleFocus = () => {
  isFocused.value = true;
  uiStore.removeInputHandler(inputHandler);
  uiStore.pushInputHandler(inputHandler);
  if (inputValue.value.trim().length > 0) {
    showDropdown.value = true;
  }
};

const handleBlur = () => {
  setTimeout(() => {
    if (!containerRef.value?.contains(document.activeElement)) {
      isFocused.value = false;
      showDropdown.value = false;
      uiStore.removeInputHandler(inputHandler);
    }
  }, 150);
};

let typingTimer: ReturnType<typeof setTimeout> | null = null;
const handleInput = () => {
  cancelPlainSearch();
  if (typingTimer) clearTimeout(typingTimer);
  typingTimer = setTimeout(() => {
    typingTimer = null;
    // Live typing uses the same raw-word path as Enter; facet selection stays explicit.
    emitSearchTokens();
  }, 180);
  if (inputValue.value.trim().length > 0) {
    showDropdown.value = true;
  } else {
    showDropdown.value = false;
  }
};

const selectFacet = (option: FacetOption) => {
  if (option.type === 'all') {
    tokens.value = tokens.value.filter(token => !['scope', 'person', 'tag', 'object', 'scene', 'text', 'ocr'].includes(token.type));
    showDropdown.value = false;
    selectedIndex.value = -1;
    emitSearchTokens();
    return;
  }
  const type = option.type === 'text' ? 'ocr' : option.type;
  const value = (option.value || inputValue.value).trim();
  if (!value) return;
  if (tokens.value.some(token => token.type === type && token.value === value)) {
    showDropdown.value = false;
    return;
  }
  tokens.value.push({
    type,
    value,
  });
  inputValue.value = '';
  showDropdown.value = false;
  selectedIndex.value = -1;
  focusInput();
  emitSearchTokens();
};

const removeToken = (index: number) => {
  if (index >= 0 && index < tokens.value.length) {
    tokens.value.splice(index, 1);
    focusInput();
    emitSearchTokens();
  }
};

const emitSearchTokens = () => {
  if (typingTimer) clearTimeout(typingTimer);
  typingTimer = null;
  const payload: SearchToken[] = tokens.value.map(t => ({
    type: t.type,
    value: t.value,
  }));
  const raw = inputValue.value.trim();
  if (raw.length > 0) {
    payload.push({
      type: 'raw',
      value: raw,
    });
  }

  emit('search-tokens', payload);
  emit('update:modelValue', raw);
  emit('search', payload);
  submitPlainSearch();
};

const handleSearchSubmit = () => {
  const now = Date.now();
  if (now - lastSubmitTime < 100) return;
  lastSubmitTime = now;

  showDropdown.value = false;
  selectedIndex.value = -1;
  emitSearchTokens();
  searchInputRef.value?.blur();
  isFocused.value = false;
  uiStore.removeInputHandler(inputHandler);
};

const handleInputKeyDown = (event: KeyboardEvent) => {
  if (event.key === 'ArrowDown') {
    if (showDropdown.value && facetOptions.value.length > 0) {
      event.preventDefault();
      selectedIndex.value = (selectedIndex.value + 1) % facetOptions.value.length;
    }
  } else if (event.key === 'ArrowUp') {
    if (showDropdown.value && facetOptions.value.length > 0) {
      event.preventDefault();
      selectedIndex.value = selectedIndex.value <= 0
        ? facetOptions.value.length - 1
        : selectedIndex.value - 1;
    }
  } else if (event.key === 'Enter') {
    event.preventDefault();
    if (showDropdown.value && selectedIndex.value >= 0 && selectedIndex.value < facetOptions.value.length) {
      selectFacet(facetOptions.value[selectedIndex.value]);
    } else {
      handleSearchSubmit();
    }
  } else if (event.key === 'Escape') {
    event.preventDefault();
    if (showDropdown.value) {
      showDropdown.value = false;
      selectedIndex.value = -1;
    } else if (isFocused.value) {
      clickCancel();
    }
  } else if (event.key === 'Backspace') {
    if (inputValue.value.length === 0 && tokens.value.length > 0) {
      tokens.value.pop();
      emitSearchTokens();
    }
  }
};

function handleGlobalKeyDown(event: any) {
  if (!isFocused.value || !uiStore.isInputActive(inputHandler)) return;

  const { key } = event.payload;
  switch (key) {
    case 'Enter':
      if (showDropdown.value && selectedIndex.value >= 0 && selectedIndex.value < facetOptions.value.length) {
        selectFacet(facetOptions.value[selectedIndex.value]);
      } else {
        handleSearchSubmit();
      }
      break;
    case 'Escape':
      if (showDropdown.value) {
        showDropdown.value = false;
        selectedIndex.value = -1;
      } else if (isFocused.value) {
        clickCancel();
      }
      break;
    default:
      break;
  }
}

const clickCancel = () => {
  inputValue.value = '';
  tokens.value = [];
  showDropdown.value = false;
  selectedIndex.value = -1;
  emitSearchTokens();
  searchInputRef.value?.blur();
  isFocused.value = false;
  uiStore.removeInputHandler(inputHandler);
};

defineExpose({
  focusInput,
  isFocused,
  tokens,
  clearTokens: () => {
    tokens.value = [];
    emitSearchTokens();
  },
  setTokens: (newTokens: SearchToken[]) => {
    tokens.value = [...newTokens];
    emitSearchTokens();
  },
});
</script>
