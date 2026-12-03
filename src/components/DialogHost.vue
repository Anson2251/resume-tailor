<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { NButton, NInput, NModal } from 'naive-ui'
import { acceptDialog, ackNotify, dialogQueue, dismissDialog, submitPrompt } from '../data/dialogs'
import StreamMarkdown from './StreamMarkdown.vue'

const queue = dialogQueue()
const current = computed(() => queue.queue[0] ?? null)
const draft = ref('')

// Each prompt opens with its initial value (never a previous draft).
watch(
	current,
	(next) => {
		draft.value = next && next.kind === 'prompt' ? (next.initial ?? '') : ''
	},
	{ immediate: true },
)

/**
 * NModal reports every internal close (mask, Esc, the header ×) through
 * `update:show`; each one resolves the queue head as dismissed, like the old
 * close handler. Answering a dialog mutates the queue instead, so `:show` follows
 * the next queued dialog without ever emitting this event.
 */
function onUpdateShow(show: boolean): void {
	if (!show) dismissDialog()
}

/** The old modal came in md/lg widths; the card preset takes an explicit width. */
const modalWidth = computed(() =>
	current.value && current.value.kind !== 'prompt' && current.value.markdown
		? 'min(512px, calc(100vw - 32px))'
		: 'min(448px, calc(100vw - 32px))',
)

function onEnter(): void {
	const next = current.value
	if (!next) return
	if (next.kind === 'prompt') submitPrompt(draft.value)
	else if (next.kind === 'confirm') acceptDialog()
	else ackNotify()
}
</script>

<template>
	<NModal
		:show="!!current"
		preset="card"
		closable
		:bordered="false"
		:mask-closable="true"
		:close-on-esc="true"
		:style="{ width: modalWidth }"
		@update:show="onUpdateShow"
	>
		<template #header>
			<h3 v-if="current" class="text-base font-semibold">{{ current.title }}</h3>
		</template>
		<template v-if="current">
			<template v-if="current.kind === 'prompt'">
				<p v-if="current.label" class="text-sm text-body-subtle">{{ current.label }}</p>
				<div class="mt-3">
					<NInput
						v-model:value="draft"
						:placeholder="current.placeholder"
						:maxlength="current.maxLength"
						@keyup.enter="onEnter"
					/>
				</div>
			</template>
			<StreamMarkdown v-else-if="current.markdown" :text="current.body" />
			<p v-else class="text-sm text-body-subtle">{{ current.body }}</p>
		</template>
		<template #footer>
			<div v-if="current" class="flex justify-end gap-2">
				<NButton v-if="current.kind === 'notify'" type="primary" @click="ackNotify">OK</NButton>
				<template v-else>
					<NButton secondary @click="dismissDialog">Cancel</NButton>
					<NButton v-if="current.kind === 'confirm'" :type="current.danger ? 'error' : 'primary'" @click="acceptDialog">
						{{ current.confirmLabel }}
					</NButton>
					<NButton v-else type="primary" :disabled="!draft.trim()" @click="submitPrompt(draft)">
						{{ current.confirmLabel }}
					</NButton>
				</template>
			</div>
		</template>
	</NModal>
</template>
