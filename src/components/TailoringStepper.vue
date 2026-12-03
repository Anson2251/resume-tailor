<script setup lang="ts">
import { computed } from 'vue'
import { NButton } from 'naive-ui'
import { tailoringProgress } from '../data/progress'
import type { Job } from '../data/types'

/**
 * Tailoring checklist (0.3.0 §6). Thin by design: derivation lives in
 * `data/progress.ts`, writes go through the workspace store, and pane routing
 * is emitted to App so this component owns no navigation.
 */
const props = defineProps<{
	job: Job
}>()

const emit = defineEmits<{
	(e: 'open-jd'): void
	(e: 'map-gaps'): void
	(e: 'mark-analyzed'): void
	(e: 'open-preview', doc: 'resume' | 'letter'): void
	(e: 'mark-ready'): void
}>()

const progress = computed(() => tailoringProgress(props.job))
</script>

<template>
	<section
		v-if="progress.applies"
		class="no-print shrink-0 rounded-lg border border-default bg-neutral-primary-medium px-3 py-2"
		aria-label="Tailoring progress"
	>
		<div class="mb-1 flex items-baseline justify-between gap-2">
			<p class="text-xs font-semibold tracking-wide text-body-subtle uppercase">Tailoring</p>
			<span class="text-xs text-body-subtle">{{ progress.done }}/{{ progress.total }}</span>
		</div>
		<ul class="flex flex-col gap-0.5">
			<li v-for="stage in progress.stages" :key="stage.id" class="flex min-w-0 items-center gap-2 text-xs">
				<span
					class="size-2 shrink-0 rounded-full"
					:class="stage.done ? 'bg-brand' : 'bg-neutral-quaternary'"
					:aria-label="stage.done ? 'done' : 'not done'"
					role="img"
				/>
				<span class="w-24 shrink-0 font-medium" :class="stage.done ? 'text-heading' : 'text-body'">
					{{ stage.label }}
				</span>
				<span class="min-w-0 flex-1 truncate text-body-subtle">{{ stage.detail }}</span>
				<template v-if="stage.id === 'jd' && !stage.done">
					<NButton size="tiny" secondary @click="emit('open-jd')">Open JD</NButton>
				</template>
				<template v-else-if="stage.id === 'analyzed' && !stage.done">
					<NButton size="tiny" secondary @click="emit('map-gaps')">Map my gaps</NButton>
					<NButton size="tiny" quaternary @click="emit('mark-analyzed')">Mark analyzed</NButton>
				</template>
				<template v-else-if="stage.id === 'analyzed' && stage.done">
					<NButton size="tiny" quaternary @click="emit('map-gaps')">Re-run</NButton>
				</template>
				<template v-else-if="stage.id === 'tailored'">
					<NButton size="tiny" secondary @click="emit('open-preview', 'resume')">Review resume</NButton>
				</template>
				<template v-else-if="stage.id === 'letter'">
					<NButton size="tiny" secondary @click="emit('open-preview', 'letter')">Review letter</NButton>
				</template>
				<template v-else-if="stage.id === 'ready' && !stage.done">
					<NButton size="tiny" type="primary" @click="emit('mark-ready')">Mark ready</NButton>
				</template>
			</li>
		</ul>
	</section>
</template>
