<script setup lang="ts">
import { computed } from 'vue'
import { NSpin, NStep, NSteps } from 'naive-ui'
import { initialTailoringState } from '../agent/initialTailoring'
import { tailoringProgress } from '../data/progress'
import type { Job } from '../data/types'

/**
 * Progress-only view for the unattended first tailoring pass (0.3.0 §6).
 * The Agent pane shows this and nothing else while Mira works; the normal
 * chat returns as soon as the run ends.
 */
const props = defineProps<{
	job: Job
}>()

const progress = computed(() => tailoringProgress(props.job))
const state = computed(() => initialTailoringState(props.job.id))
const current = computed(() => Math.min(progress.value.done + 1, progress.value.total))
const activity = computed(() => {
	if (state.value.status === 'error') return state.value.error || 'Mira stopped unexpectedly.'
	return progress.value.stages[progress.value.done]?.detail ?? 'Wrapping up'
})
</script>

<template>
	<section
		class="no-print flex min-h-0 flex-1 flex-col gap-4 rounded-lg border border-default bg-neutral-primary-medium p-4"
		aria-live="polite"
		aria-label="Initial tailoring progress"
	>
		<div>
			<p class="text-xs font-semibold tracking-wide text-body-subtle uppercase">Initial tailoring</p>
			<h3 class="mt-1 text-sm font-semibold text-heading">
				Mira is tailoring {{ job.company || job.name || 'this application' }}
			</h3>
			<p class="mt-1 text-xs leading-relaxed text-body-subtle">
				She reads the posting, maps the gaps, tailors the resume and drafts the cover letter. If she needs a fact that
				isn't in your resume she will stop and ask. This keeps running if you switch panes.
			</p>
		</div>

		<NSteps :current="current" vertical size="small">
			<NStep v-for="stage in progress.stages" :key="stage.id" :title="stage.label" :description="stage.detail" />
		</NSteps>

		<div class="mt-auto flex items-center gap-2 text-xs text-body-subtle">
			<NSpin :size="14" />
			<span>{{ activity }}…</span>
		</div>
	</section>
</template>
