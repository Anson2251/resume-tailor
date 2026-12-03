<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { getScroll, setScroll } from '../data/panelUi'
import { NButton, NUpload, NUploadDragger } from 'naive-ui'
import type { UploadOnChange } from 'naive-ui'
import { attachJdPdf, jdBlobUrl, jdSourceLabel, loadJdPdf } from '../agent/jd'
import type { Job } from '../data/types'

const props = defineProps<{
	job: Job
	/** panelUi key: extracted-text scroll survives pane switches. */
	scrollKey?: string
}>()

const emit = defineEmits<{
	(e: 'attached'): void
}>()

const jdLabel = computed(() => jdSourceLabel(props.job) ?? '')

const textScroll = ref<HTMLElement | null>(null)

function restoreTextScroll(): void {
	const el = textScroll.value
	if (!el || !props.scrollKey) return
	const saved = getScroll(props.scrollKey)
	if (saved.top) el.scrollTop = saved.top
}

function onTextScroll(): void {
	const el = textScroll.value
	if (!el || !props.scrollKey) return
	setScroll(props.scrollKey, { top: el.scrollTop })
}

const blobUrl = ref<string | null>(null)
const loading = ref(false)
const busy = ref(false)
const notice = ref('')
const missing = ref(false)

function revoke(): void {
	if (blobUrl.value) URL.revokeObjectURL(blobUrl.value)
	blobUrl.value = null
}

async function load(): Promise<void> {
	revoke()
	notice.value = ''
	missing.value = false
	const refId = props.job.jdSource?.pdfRefId
	if (!refId) return
	loading.value = true
	try {
		const data = await loadJdPdf(refId)
		if (!data) {
			missing.value = true
			return
		}
		blobUrl.value = jdBlobUrl(data)
	} finally {
		loading.value = false
	}
}

watch(() => [props.job.id, props.job.jdSource?.pdfRefId, props.job.jdSource?.extractedAt], load, { immediate: true })
onMounted(() => {
	requestAnimationFrame(restoreTextScroll)
})
onBeforeUnmount(revoke)

async function onPick(file: File | null): Promise<void> {
	if (!file || busy.value) return
	notice.value = ''
	busy.value = true
	try {
		const res = await attachJdPdf(props.job, file)
		// load() clears the notice first, so report the result after it.
		await load()
		if (res.error) notice.value = res.error
		else {
			if (res.warning) notice.value = res.warning
			emit('attached')
		}
	} catch (error) {
		console.error('[jd] replace failed:', error)
		notice.value = 'Could not read that PDF.'
	} finally {
		busy.value = false
	}
}

// NUpload keeps its own file list; we only care about the picked file and
// nothing is uploaded (`default-upload` is off). Ignore entries without a File.
const onUploadChange: UploadOnChange = ({ file }) => {
	if (!file.file) return
	void onPick(file.file)
}
</script>

<template>
	<div class="flex min-h-0 flex-col gap-3">
		<div
			v-if="job.kind === 'master'"
			class="rounded-lg border border-default bg-neutral-secondary px-3 py-2 text-xs text-body-subtle"
		>
			Master holds the shared content — it has no JD. Select a job to attach its posting.
		</div>
		<div class="no-print flex flex-nowrap items-center gap-2">
			<template v-if="job.jdSource">
				<span class="flex flex-1 flex-nowrap text-xs text-nowrap text-body-subtle">
					<span class="truncate">{{ jdLabel }}</span>
				</span>
				<div class="shrink-0">
					<NUpload
						:default-upload="false"
						:show-file-list="false"
						accept="application/pdf,.pdf"
						:disabled="busy"
						@change="onUploadChange"
					>
						<NButton size="tiny" secondary class="text-nowrap" :disabled="busy">
							{{ busy ? 'Reading…' : 'Replace JD' }}
						</NButton>
					</NUpload>
				</div>
			</template>
		</div>
		<NUpload
			v-if="!job.jdSource && job.kind !== 'master'"
			:default-upload="false"
			:show-file-list="false"
			accept="application/pdf,.pdf"
			:disabled="busy || loading"
			@change="onUploadChange"
		>
			<NUploadDragger>
				<div class="flex min-h-44 flex-col items-center justify-center gap-2">
					<svg
						aria-hidden="true"
						class="size-8 text-body-subtle"
						fill="none"
						viewBox="0 0 20 16"
						xmlns="http://www.w3.org/2000/svg"
					>
						<path
							d="M13 13h3a3 3 0 0 0 0-6h-.025A5.56 5.56 0 0 0 16 6.5 5.5 5.5 0 0 0 5.207 5.021C5.137 5.017 5.071 5 5 5a4 4 0 0 0 0 8h2.167M10 15V6m0 0L8 8m2-2 2 2"
							stroke-linecap="round"
							stroke-linejoin="round"
							stroke-width="2"
							stroke="currentColor"
						/>
					</svg>
					<p class="text-sm text-body-subtle">
						<span class="font-semibold">{{ busy ? 'Reading…' : 'Click to upload' }}</span>
						{{ busy ? '' : 'the JD PDF or drag and drop' }}
					</p>
				</div>
			</NUploadDragger>
		</NUpload>
		<p v-if="notice" class="text-xs text-amber-600">{{ notice }}</p>
		<div v-if="loading" class="text-sm text-body-subtle">Loading PDF…</div>
		<div v-else-if="missing" class="rounded-lg border border-dashed border-default p-4 text-sm text-body-subtle">
			JD PDF missing — it isn't part of workspace exports. Re-attach it with the dropzone above.
		</div>
		<iframe
			v-else-if="blobUrl"
			:src="blobUrl"
			title="Job description PDF"
			class="min-h-[50vh] w-full flex-1 rounded-lg border border-default bg-neutral-primary"
		/>
		<div v-if="job.jobDescription" ref="textScroll" class="min-h-0 overflow-y-auto" @scroll.passive="onTextScroll">
			<p class="mb-1 block text-xs font-semibold tracking-wide text-body-subtle uppercase">
				Extracted text (read-only)
			</p>
			<pre class="rounded-lg bg-neutral-secondary p-3 text-xs whitespace-pre-wrap text-body">{{
				job.jobDescription
			}}</pre>
		</div>
	</div>
</template>
