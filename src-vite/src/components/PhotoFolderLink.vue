<template>
  <button v-if="folder" type="button" data-photo-folder-link
    class="min-w-0 cursor-pointer text-left text-xs leading-4 text-base-content/75 hover:text-primary [overflow-wrap:anywhere]"
    :title="folder" @pointerdown.stop @dblclick.stop @click.stop="$emit('open')">{{ folder }}</button>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import { getFolderPath } from '@/common/utils';
const props = defineProps<{ filePath?: string }>();
defineEmits(['open']);
const folder = computed(() => getFolderPath(props.filePath));
</script>
