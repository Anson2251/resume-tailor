<script setup lang="ts">
import type { ExcerptSegment } from '../data/search'

defineProps<{
	segments: ExcerptSegment[]
}>()
</script>

<template>
	<template v-for="(seg, i) in segments" :key="i"
		><mark v-if="seg.hit" class="rounded bg-yellow-200 px-px text-inherit dark:bg-yellow-600/60">{{ seg.text }}</mark
		><span v-else>{{ seg.text }}</span></template
	>
</template>
