<script setup lang="ts">
import { computed, ref } from 'vue'
import { Icon } from '@vicons/utils'
import { NButton, NInput, NModal, NUpload } from 'naive-ui'
import type { UploadFileInfo } from 'naive-ui'
import { Copy16Regular, Dismiss16Regular, Edit16Regular } from '../data/icons'
import type { Job, MasterResume } from '../data/types'

const activeId = defineModel<string>({ required: true })
const props = defineProps<{
	jobs: Job[]
	master: MasterResume
}>()
const emit = defineEmits<{
	(e: 'create', payload: { company: string; role: string; file: File | null }): void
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
const company = ref('')
const role = ref('')
const file = ref<File | null>(null)
const uploadFiles = ref<UploadFileInfo[]>([])
const fileError = ref('')

const showEdit = ref(false)
const editId = ref('')
const editIsMaster = ref(false)
const editName = ref('')
const editCompany = ref('')
const editRole = ref('')

/** Local-only pick: NUpload never uploads (`default-upload` is off). */
function onFileChange(data: { file: UploadFileInfo }): void {
	const picked = data.file.file ?? null
	fileError.value = ''
	if (picked && picked.size > 10 * 1024 * 1024) {
		fileError.value = 'That PDF is larger than 10MB.'
		file.value = null
		uploadFiles.value = []
		return
	}
	file.value = picked
	uploadFiles.value = picked ? [data.file] : []
}

function submitNew(): void {
	emit('create', { company: company.value.trim(), role: role.value.trim(), file: file.value })
	company.value = ''
	role.value = ''
	file.value = null
	uploadFiles.value = []
	fileError.value = ''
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
			:style="{ width: '480px', maxWidth: 'calc(100vw - 32px)' }"
		>
			<template #header>
				<h3 class="text-base font-semibold">New job</h3>
			</template>
			<div class="flex flex-col gap-4">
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
						The JD text is read-only — replaced by uploading a new file.
					</p>
				</div>
			</div>
			<template #footer>
				<div class="flex justify-end gap-2">
					<NButton secondary @click="showNew = false">Cancel</NButton>
					<NButton type="primary" @click="submitNew">Create job</NButton>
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
