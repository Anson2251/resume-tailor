<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { Icon } from '@vicons/utils'
import { NButton, NInput, NModal, NSpin, NUpload } from 'naive-ui'
import type { UploadFileInfo } from 'naive-ui'
import { Copy16Regular, Dismiss16Regular, Edit16Regular } from '../data/icons'
import type { Job, MasterResume } from '../data/types'
import { loadAgentSettings } from '../agent/agentSettings'
import { extractPostingMeta } from '../agent/extract'
import { JD_MAX_BYTES, JD_MAX_TEXT_CHARS, extractJdText } from '../agent/jd'
import { getApiKey } from '../agent/keyring'

const activeId = defineModel<string>({ required: true })
const props = defineProps<{
	jobs: Job[]
	master: MasterResume
}>()
const emit = defineEmits<{
	(
		e: 'create',
		payload: {
			company: string
			role: string
			postingId?: string
			url?: string
			file: File | null
			text?: string
		},
	): void
	(e: 'duplicate', id: string): void
	(e: 'update', payload: { id: string; name: string; company: string; role: string }): void
	(e: 'remove', id: string): void
	(e: 'clear-overrides'): void
}>()

const masterJob = computed(() => props.jobs.find((j) => j.kind === 'master'))
const jobProfiles = computed(() => props.jobs.filter((j) => j.kind !== 'master'))
const activeIsMaster = computed(() => masterJob.value?.id === activeId.value)

/** Shared content items living on the master (for the subtitle count). */
const sharedCount = computed(() => {
	const m = props.master
	const customs = (m.customSections || []).reduce((n, s) => n + (s.items || []).length, 0)
	return m.experience.length + m.projects.length + m.education.length + m.skills.length + customs
})

function statusOf(job: Job): { dot: string; label: string } {
	const tailored = Object.keys(job.overrides || {}).length > 0
	const letter = !!(job.letter?.body || '').trim()
	if (tailored && letter) return { dot: 'bg-emerald-500', label: 'Tailored + cover letter' }
	if (tailored || letter) return { dot: 'bg-amber-500', label: 'Draft in progress' }
	return { dot: 'bg-neutral-quaternary', label: 'Not tailored yet' }
}

const showNew = ref(false)
/** Whether the entry is Mira's posting triage or the manual fallback. */
const miraChecked = ref(false)
const miraReady = ref(false)
const step = ref<'source' | 'analyzing' | 'confirm'>('source')
const jdMode = ref<'paste' | 'pdf'>('paste')
const jdText = ref('')
const jdUrl = ref('')
const company = ref('')
const role = ref('')
const postingId = ref('')
const file = ref<File | null>(null)
const uploadFiles = ref<UploadFileInfo[]>([])
const fileError = ref('')
const sourceError = ref('')
const metaNote = ref('')
const analyzingPhase = ref<'reading' | 'extracting'>('reading')
/** Guards late extraction results after Cancel/close/reopen. */
let analysisRun = 0

const hasSource = computed(() => (jdMode.value === 'paste' ? !!jdText.value.trim() : !!file.value))
const jdTooLong = computed(() => jdText.value.length > JD_MAX_TEXT_CHARS)
const jdCount = computed(() => `${jdText.value.length.toLocaleString()} / ${JD_MAX_TEXT_CHARS.toLocaleString()}`)

const showEdit = ref(false)
const editId = ref('')
const editIsMaster = ref(false)
const editName = ref('')
const editCompany = ref('')
const editRole = ref('')

watch(showNew, (open) => {
	if (!open) {
		analysisRun++
		return
	}
	resetNew()
	void checkMira()
})

/** Mira reads the posting only when a provider, a model and a key are all present. */
async function checkMira(): Promise<void> {
	miraChecked.value = false
	miraReady.value = false
	try {
		const settings = loadAgentSettings()
		const key = settings.provider ? await getApiKey(settings.provider) : null
		miraReady.value = !!settings.provider && !!settings.modelId && !!key
	} catch {
		miraReady.value = false
	} finally {
		miraChecked.value = true
	}
}

function resetNew(): void {
	analysisRun++
	analyzingPhase.value = 'reading'
	step.value = 'source'
	jdMode.value = 'paste'
	jdText.value = ''
	jdUrl.value = ''
	company.value = ''
	role.value = ''
	postingId.value = ''
	file.value = null
	uploadFiles.value = []
	fileError.value = ''
	sourceError.value = ''
	metaNote.value = ''
}

/** Local-only pick: NUpload never uploads (`default-upload` is off). */
function onFileChange(data: { file: UploadFileInfo }): void {
	const picked = data.file.file ?? null
	fileError.value = ''
	if (picked && picked.size > JD_MAX_BYTES) {
		fileError.value = 'That PDF is larger than 10MB.'
		file.value = null
		uploadFiles.value = []
		return
	}
	file.value = picked
	uploadFiles.value = picked ? [data.file] : []
}

/** Step 2: read the posting (PDF locally), then ask the model for its metadata. */
async function startAnalysis(): Promise<void> {
	if (!hasSource.value || step.value === 'analyzing') return
	const run = ++analysisRun
	sourceError.value = ''
	metaNote.value = ''
	analyzingPhase.value = 'reading'
	step.value = 'analyzing'
	let text = ''
	if (jdMode.value === 'paste') {
		text = jdText.value.trim()
	} else {
		const picked = file.value
		if (!picked) return
		try {
			text = (await extractJdText(await picked.arrayBuffer())).text.trim()
		} catch {
			step.value = 'source'
			sourceError.value = 'Could not read that PDF.'
			return
		}
		if (!text) {
			step.value = 'source'
			sourceError.value = 'No selectable text in this PDF — paste the posting text instead.'
			return
		}
	}
	if (text.length > JD_MAX_TEXT_CHARS) {
		step.value = 'source'
		sourceError.value = 'That posting is too long — paste the posting body only.'
		return
	}
	analyzingPhase.value = 'extracting'
	const meta = await extractPostingMeta(text)
	// Cancelled, closed, or restarted while the model was working: drop the result.
	if (run !== analysisRun) return
	if (meta) {
		company.value = meta.company
		role.value = meta.role
		postingId.value = meta.postingId
		metaNote.value = 'Read from the posting — fix anything that looks wrong before creating the job.'
	} else {
		metaNote.value = "Mira couldn't read the posting details — fill these in."
	}
	step.value = 'confirm'
}

function submitNew(): void {
	if (miraReady.value) {
		if (step.value !== 'confirm') return
		emit('create', {
			company: company.value.trim(),
			role: role.value.trim(),
			postingId: postingId.value.trim(),
			url: jdUrl.value.trim(),
			file: jdMode.value === 'pdf' ? file.value : null,
			text: jdMode.value === 'paste' ? jdText.value.trim() : undefined,
		})
	} else {
		emit('create', { company: company.value.trim(), role: role.value.trim(), file: file.value })
	}
	resetNew()
	showNew.value = false
}

/** Open the edit dialog seeded from the job (master has no company/role). */
function openEdit(job: Job): void {
	editId.value = job.id
	editIsMaster.value = job.kind === 'master'
	editName.value = job.name
	editCompany.value = job.company
	editRole.value = job.jobTitleTarget
	showEdit.value = true
}

function submitEdit(): void {
	emit('update', {
		id: editId.value,
		name: editName.value.trim(),
		company: editCompany.value.trim(),
		role: editRole.value.trim(),
	})
	showEdit.value = false
}

defineExpose({ openEdit })

function rowClass(active: boolean): string {
	return active ? 'border-brand-subtle bg-brand-softer font-semibold' : 'border-transparent hover:bg-neutral-tertiary'
}
</script>

<template>
	<div class="no-print flex min-h-0 flex-col gap-4 pr-8">
		<!-- Level 1: the shared source of truth (no JD, no tailoring of its own). -->
		<section class="sticky top-0 bg-neutral-secondary pb-2">
			<span class="px-1 text-xs font-semibold tracking-wide text-body-subtle uppercase">Master</span>
			<div
				v-if="masterJob"
				:key="masterJob.id"
				role="tab"
				:aria-selected="activeId === masterJob.id"
				tabindex="0"
				class="group mt-1 flex cursor-pointer items-center gap-2 rounded-lg border px-2.5 py-2 text-left text-[13px]"
				:class="rowClass(activeId === masterJob.id)"
				@click="activeId = masterJob.id"
				@keyup.enter="activeId = masterJob.id"
			>
				<span
					class="flex h-5 w-5 shrink-0 items-center justify-center rounded-md bg-slate-500 text-[10px] font-bold text-white"
					title="Shared canonical content"
					>M</span
				>
				<span class="min-w-0 flex-1">
					<span class="block truncate">{{ masterJob.name || 'Master' }}</span>
					<span class="block truncate text-[11px] font-normal text-body-subtle">
						{{ sharedCount }} shared items · edits affect all jobs
					</span>
				</span>
				<span class="hidden shrink-0 group-hover:flex">
					<NButton size="tiny" secondary title="Edit" @click.stop="openEdit(masterJob)">
						<template #icon>
							<Icon size="16"><Edit16Regular /></Icon>
						</template>
					</NButton>
				</span>
			</div>
		</section>

		<!-- Level 2: tailored applications, each a view over the master. -->
		<section class="flex min-h-0 flex-col">
			<div class="flex items-center justify-between px-1 sticky top-21 bg-neutral-secondary">
				<span class="text-xs font-semibold tracking-wide text-body-subtle uppercase">
					Jobs<span v-if="jobProfiles.length"> · {{ jobProfiles.length }}</span>
				</span>
				<span class="m-1">
					<NButton size="tiny" secondary @click="showNew = true">+ New job</NButton>
				</span>
			</div>
			<div class="flex min-h-0 flex-col gap-1 overflow-y-auto">
				<div
					v-for="job in jobProfiles"
					:key="job.id"
					role="tab"
					:aria-selected="activeId === job.id"
					tabindex="0"
					class="group flex cursor-pointer items-center gap-2 rounded-lg border px-2.5 py-2 text-left text-[13px] h-10"
					:class="rowClass(activeId === job.id)"
					@click="activeId = job.id"
					@keyup.enter="activeId = job.id"
				>
					<span class="h-2 w-2 shrink-0 rounded-full" :class="statusOf(job).dot" :title="statusOf(job).label" />
					<span class="min-w-0 flex-1 truncate">
						{{ job.company || 'Untitled' }} — {{ job.jobTitleTarget || job.name }}
					</span>
					<span class="hidden shrink-0 gap-1 group-hover:flex">
						<NButton size="tiny" secondary title="Duplicate job" @click.stop="emit('duplicate', job.id)">
							<template #icon>
								<Icon size="16"><Copy16Regular /></Icon>
							</template>
						</NButton>
						<NButton size="tiny" secondary title="Edit job" @click.stop="openEdit(job)">
							<template #icon>
								<Icon size="16"><Edit16Regular /></Icon>
							</template>
						</NButton>
						<NButton size="tiny" secondary type="error" title="Delete job" @click.stop="emit('remove', job.id)">
							<template #icon>
								<Icon size="16"><Dismiss16Regular /></Icon>
							</template>
						</NButton>
					</span>
				</div>
				<p
					v-if="!jobProfiles.length"
					class="rounded-lg border border-dashed border-default px-2.5 py-3 text-xs text-body-subtle"
				>
					No applications yet — create a job to tailor the master for a role.
				</p>
			</div>
			<div v-if="!activeIsMaster" class="mt-1">
				<NButton size="tiny" secondary block @click="emit('clear-overrides')">Reset active job customizations</NButton>
			</div>
		</section>

		<NModal
			v-model:show="showNew"
			preset="card"
			:bordered="false"
			:style="{ width: '520px', maxWidth: 'calc(100vw - 32px)' }"
		>
			<template #header>
				<h3 class="text-base font-semibold">New job</h3>
			</template>
			<div v-if="!miraChecked" class="flex items-center gap-2 py-4 text-sm text-body-subtle">
				<NSpin :size="14" />
				Checking Mira…
			</div>
			<div v-else-if="!miraReady" class="flex flex-col gap-4">
				<label class="flex flex-col gap-1">
					<span class="text-[13px] font-medium text-body">Company</span>
					<NInput v-model:value="company" placeholder="Acme Inc." />
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[13px] font-medium text-body">Role</span>
					<NInput v-model:value="role" placeholder="Frontend Engineer" />
				</label>
				<div>
					<span class="block text-[13px] font-medium text-body">Job description (PDF)</span>
					<div class="mt-1 flex items-center gap-2">
						<span class="inline-flex shrink-0">
							<NUpload
								v-model:file-list="uploadFiles"
								accept="application/pdf,.pdf"
								:default-upload="false"
								:show-file-list="false"
								@change="onFileChange"
							>
								<NButton size="small" secondary>Choose PDF</NButton>
							</NUpload>
						</span>
						<span class="min-w-0 flex-1 truncate text-xs text-body-subtle">{{ file?.name || 'No PDF selected' }}</span>
					</div>
					<p v-if="fileError" class="mt-1 text-xs text-danger">{{ fileError }}</p>
					<p v-else class="mt-1 text-xs text-body-subtle">
						Optional — you can attach the posting later from the JD pane.
					</p>
				</div>
			</div>
			<div v-else-if="step === 'source'" class="flex flex-col gap-3">
				<p class="text-xs text-body-subtle">
					Add the posting and Mira will find the company, role and posting number for you.
				</p>
				<div class="flex gap-2">
					<NButton size="small" :type="jdMode === 'paste' ? 'primary' : 'default'" @click="jdMode = 'paste'">
						Paste text
					</NButton>
					<NButton size="small" :type="jdMode === 'pdf' ? 'primary' : 'default'" @click="jdMode = 'pdf'">PDF</NButton>
				</div>
				<template v-if="jdMode === 'paste'">
					<NInput
						v-model:value="jdText"
						type="textarea"
						:autosize="{ minRows: 7, maxRows: 14 }"
						placeholder="Paste the posting body here"
					/>
					<p class="text-xs" :class="jdTooLong ? 'text-danger' : 'text-body-subtle'">
						{{ jdCount }}<span v-if="jdTooLong"> — paste the posting body only</span>
					</p>
				</template>
				<template v-else>
					<div class="flex items-center gap-2">
						<span class="inline-flex shrink-0">
							<NUpload
								v-model:file-list="uploadFiles"
								accept="application/pdf,.pdf"
								:default-upload="false"
								:show-file-list="false"
								@change="onFileChange"
							>
								<NButton size="small" secondary>Choose PDF</NButton>
							</NUpload>
						</span>
						<span class="min-w-0 flex-1 truncate text-xs text-body-subtle">{{ file?.name || 'No PDF selected' }}</span>
					</div>
					<p v-if="fileError" class="text-xs text-danger">{{ fileError }}</p>
				</template>
				<label class="flex flex-col gap-1">
					<span class="text-[13px] font-medium text-body">Posting URL (optional)</span>
					<NInput v-model:value="jdUrl" placeholder="https://…" />
				</label>
				<p v-if="sourceError" class="text-xs text-danger">{{ sourceError }}</p>
			</div>
			<div v-else-if="step === 'analyzing'" class="flex flex-col gap-2 py-3 text-sm">
				<div class="flex items-center gap-2">
					<span v-if="analyzingPhase === 'extracting'" class="text-emerald-600 dark:text-emerald-400">✓</span>
					<NSpin v-else :size="14" />
					<span>Read the posting</span>
				</div>
				<div
					class="flex items-center gap-2"
					:class="analyzingPhase === 'extracting' ? 'text-body' : 'text-body-subtle'"
				>
					<NSpin v-if="analyzingPhase === 'extracting'" :size="14" />
					<span v-else class="w-3.5 text-center">·</span>
					<span>Find the company, role and posting number</span>
				</div>
			</div>
			<div v-else class="flex flex-col gap-4">
				<p class="text-xs text-body-subtle">{{ metaNote }}</p>
				<label class="flex flex-col gap-1">
					<span class="text-[13px] font-medium text-body">Company</span>
					<NInput v-model:value="company" placeholder="Acme Inc." />
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[13px] font-medium text-body">Role</span>
					<NInput v-model:value="role" placeholder="Frontend Engineer" />
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[13px] font-medium text-body">Posting number</span>
					<NInput v-model:value="postingId" placeholder="Optional" />
				</label>
				<p class="text-xs text-body-subtle">
					{{ jdMode === 'pdf' ? file?.name || 'PDF posting' : `${jdText.length.toLocaleString()} characters pasted` }}
				</p>
			</div>
			<template #footer>
				<div class="flex justify-end gap-2">
					<template v-if="!miraChecked">
						<NButton secondary @click="showNew = false">Cancel</NButton>
					</template>
					<template v-else-if="!miraReady">
						<NButton secondary @click="showNew = false">Cancel</NButton>
						<NButton type="primary" @click="submitNew">Create job</NButton>
					</template>
					<template v-else-if="step === 'source'">
						<NButton secondary @click="showNew = false">Cancel</NButton>
						<NButton type="primary" :disabled="!hasSource" @click="startAnalysis">Continue</NButton>
					</template>
					<template v-else-if="step === 'analyzing'">
						<NButton secondary @click="showNew = false">Cancel</NButton>
					</template>
					<template v-else>
						<NButton secondary @click="step = 'source'">Back</NButton>
						<NButton type="primary" @click="submitNew">Create job</NButton>
					</template>
				</div>
			</template>
		</NModal>

		<NModal
			v-model:show="showEdit"
			preset="card"
			:bordered="false"
			:style="{ width: '480px', maxWidth: 'calc(100vw - 32px)' }"
		>
			<template #header>
				<h3 class="text-base font-semibold">{{ editIsMaster ? 'Edit master' : 'Edit job' }}</h3>
			</template>
			<div class="flex flex-col gap-4">
				<template v-if="!editIsMaster">
					<label class="flex flex-col gap-1">
						<span class="text-[13px] font-medium text-body">Company</span>
						<NInput v-model:value="editCompany" placeholder="Acme Inc." />
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-[13px] font-medium text-body">Role</span>
						<NInput v-model:value="editRole" placeholder="Frontend Engineer" />
					</label>
				</template>
				<div>
					<label class="flex flex-col gap-1">
						<span class="text-[13px] font-medium text-body">Name</span>
						<NInput v-model:value="editName" placeholder="Frontend Engineer" />
					</label>
					<p class="mt-1 text-xs text-body-subtle">
						{{ editIsMaster ? 'The master label.' : 'Labels this job when company or role is blank.' }}
					</p>
				</div>
			</div>
			<template #footer>
				<div class="flex justify-end gap-2">
					<NButton secondary @click="showEdit = false">Cancel</NButton>
					<NButton type="primary" @click="submitEdit">Save</NButton>
				</div>
			</template>
		</NModal>
	</div>
</template>
