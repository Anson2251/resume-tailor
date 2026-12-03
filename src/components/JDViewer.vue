<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { getScroll, setScroll } from '../data/panelUi'
import { NButton, NInput, NUpload, NUploadDragger } from 'naive-ui'
import type { UploadOnChange } from 'naive-ui'
import { JD_MAX_TEXT_CHARS, attachJdPdf, jdBlobUrl, jdSourceLabel, loadJdPdf, setJdContent } from '../agent/jd'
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

// --- Paste a posting (Phase A) -------------------------------------------
// The same box will receive bookmarklet envelopes in Phase D; `setJdContent`
// is the single ingest path for pasted text and PDFs alike.
const pasteOpen = ref(false)
const pasteText = ref('')
const pasteUrl = ref('')
const pasteBusy = ref(false)
const pasteNotice = ref('')

const showPasteForm = computed(() => props.job.kind !== 'master' && (!props.job.jdSource || pasteOpen.value))
const pasteTooLong = computed(() => pasteText.value.length > JD_MAX_TEXT_CHARS)
const canPaste = computed(() => !!pasteText.value.trim() && !pasteBusy.value)
const pasteCount = computed(() => `${pasteText.value.length.toLocaleString()} / ${JD_MAX_TEXT_CHARS.toLocaleString()}`)

function togglePaste(): void {
	pasteOpen.value = !pasteOpen.value
	pasteNotice.value = ''
	if (pasteOpen.value && !pasteText.value) {
		const source = props.job.jdSource
		// Editing a pasted posting starts from its text; a PDF's extracted text
		// is not a draft to edit, so that box opens empty.
		pasteText.value = source && source.sourceKind !== 'pdf' ? props.job.jobDescription : ''
	}
}

async function submitPaste(): Promise<void> {
	if (!canPaste.value) return
	pasteNotice.value = ''
	pasteBusy.value = true
	try {
		const res = await setJdContent(props.job, {
			text: pasteText.value,
			url: pasteUrl.value,
			source: { kind: 'pasted', filename: '(pasted text)', pageCount: 0, pdfRefId: '' },
		})
		// load() clears the shared notice first, so report the paste result after it.
		await load()
		if (res.error) pasteNotice.value = res.error
		else {
			pasteOpen.value = false
			pasteText.value = ''
			pasteUrl.value = ''
			emit('attached')
		}
	} catch (error) {
		console.error('[jd] pasting the posting failed:', error)
		pasteNotice.value = 'Could not save that text.'
	} finally {
		pasteBusy.value = false
	}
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
				<div class="flex shrink-0 items-center gap-1">
					<NButton size="tiny" quaternary class="text-nowrap" :disabled="pasteBusy" @click="togglePaste">
						{{ pasteOpen ? 'Cancel' : 'Paste' }}
					</NButton>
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
		<div
			v-if="showPasteForm"
			class="no-print flex flex-col gap-2 rounded-lg border border-default bg-neutral-secondary p-3"
		>
			<p class="text-xs font-semibold tracking-wide text-body-subtle uppercase">
				{{ job.jdSource ? 'Paste a replacement' : 'Or paste the posting' }}
			</p>
			<NInput
				v-model:value="pasteText"
				type="textarea"
				:autosize="{ minRows: 6, maxRows: 16 }"
				placeholder="Paste the posting body here"
				:disabled="pasteBusy"
			/>
			<div class="flex flex-wrap items-center gap-2">
				<NInput
					v-model:value="pasteUrl"
					class="min-w-48 flex-1"
					placeholder="Posting URL (optional)"
					:disabled="pasteBusy"
					@keyup.enter="submitPaste"
				/>
				<NButton size="small" type="primary" :disabled="!canPaste" :loading="pasteBusy" @click="submitPaste">
					Use this text
				</NButton>
			</div>
			<div v-if="pasteText" class="flex items-center gap-2 text-xs">
				<span :class="pasteTooLong ? 'text-red-600 dark:text-red-400' : 'text-body-subtle'">{{ pasteCount }}</span>
				<span v-if="pasteTooLong" class="text-red-600 dark:text-red-400">— paste the posting body only</span>
			</div>
			<p v-if="pasteNotice" class="text-xs text-amber-600">{{ pasteNotice }}</p>
		</div>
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
