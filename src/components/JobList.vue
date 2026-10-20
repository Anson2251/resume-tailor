<script setup lang="ts">
import { computed } from 'vue'
import { ref, watch } from 'vue'
import { Icon } from '@vicons/utils'
import { FwbButton, FwbFileInput, FwbInput, FwbModal } from 'flowbite-vue'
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
const file = ref<File | File[] | null>(null)
const fileError = ref('')

const showEdit = ref(false)
const editId = ref('')
const editIsMaster = ref(false)
const editName = ref('')
const editCompany = ref('')
const editRole = ref('')

watch(file, (picked) => {
	const f = Array.isArray(picked) ? picked[0] : picked
	fileError.value = ''
	if (f && f.size > 10 * 1024 * 1024) {
		fileError.value = 'That PDF is larger than 10MB.'
		file.value = null
	}
})

function submitNew(): void {
	const f = (Array.isArray(file.value) ? file.value[0] : file.value) ?? null
	emit('create', { company: company.value.trim(), role: role.value.trim(), file: f })
	company.value = ''
	role.value = ''
	file.value = null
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
	<div class="no-print flex min-h-0 flex-col gap-4">
		<!-- Level 1: the shared source of truth (no JD, no tailoring of its own). -->
		<section>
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
					<FwbButton outline size="xs" square title="Edit" @click.stop="openEdit(masterJob)">
						<Icon size="16"><Edit16Regular /></Icon>
					</FwbButton>
				</span>
			</div>
		</section>

		<!-- Level 2: tailored applications, each a view over the master. -->
		<section class="flex min-h-0 flex-col">
			<div class="flex items-center justify-between px-1">
				<span class="text-xs font-semibold tracking-wide text-body-subtle uppercase">
					Jobs<span v-if="jobProfiles.length"> · {{ jobProfiles.length }}</span>
				</span>
				<FwbButton size="xs" class="m-1" outline @click="showNew = true">+ New job</FwbButton>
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
						<FwbButton outline size="xs" square title="Duplicate job" @click.stop="emit('duplicate', job.id)">
							<Icon size="16"><Copy16Regular /></Icon>
						</FwbButton>
						<FwbButton outline size="xs" square title="Edit job" @click.stop="openEdit(job)">
							<Icon size="16"><Edit16Regular /></Icon>
						</FwbButton>
						<FwbButton color="red" outline size="xs" square title="Delete job" @click.stop="emit('remove', job.id)">
							<Icon size="16"><Dismiss16Regular /></Icon>
						</FwbButton>
					</span>
				</div>
				<p
					v-if="!jobProfiles.length"
					class="rounded-lg border border-dashed border-default px-2.5 py-3 text-xs text-body-subtle"
				>
					No applications yet — create a job to tailor the master for a role.
				</p>
			</div>
			<FwbButton
				v-if="!activeIsMaster"
				size="xs"
				outline
				class="mt-1 self-start w-full border-none"
				@click="emit('clear-overrides')"
			>
				Reset active job customizations
			</FwbButton>
		</section>

		<FwbModal v-if="showNew" size="md" @close="showNew = false">
			<template #header>
				<h3 class="text-base font-semibold">New job</h3>
			</template>
			<template #body>
				<div class="flex flex-col gap-4">
					<FwbInput v-model="company" label="Company" placeholder="Acme Inc." />
					<FwbInput v-model="role" label="Role" placeholder="Frontend Engineer" />
					<div>
						<FwbFileInput v-model="file" label="Job description (PDF)" accept="application/pdf,.pdf" />
						<p v-if="fileError" class="mt-1 text-xs text-danger">{{ fileError }}</p>
						<p v-else class="mt-1 text-xs text-body-subtle">
							The JD text is read-only — replaced by uploading a new file.
						</p>
					</div>
				</div>
			</template>
			<template #footer>
				<div class="flex justify-end gap-2">
					<FwbButton color="alternative" @click="showNew = false">Cancel</FwbButton>
					<FwbButton @click="submitNew">Create job</FwbButton>
				</div>
			</template>
		</FwbModal>

		<FwbModal v-if="showEdit" size="md" @close="showEdit = false">
			<template #header>
				<h3 class="text-base font-semibold">{{ editIsMaster ? 'Edit master' : 'Edit job' }}</h3>
			</template>
			<template #body>
				<div class="flex flex-col gap-4">
					<template v-if="!editIsMaster">
						<FwbInput v-model="editCompany" label="Company" placeholder="Acme Inc." />
						<FwbInput v-model="editRole" label="Role" placeholder="Frontend Engineer" />
					</template>
					<div>
						<FwbInput v-model="editName" label="Name" placeholder="Frontend Engineer" />
						<p class="mt-1 text-xs text-body-subtle">
							{{ editIsMaster ? 'The master label.' : 'Labels this job when company or role is blank.' }}
						</p>
					</div>
				</div>
			</template>
			<template #footer>
				<div class="flex justify-end gap-2">
					<FwbButton color="alternative" @click="showEdit = false">Cancel</FwbButton>
					<FwbButton @click="submitEdit">Save</FwbButton>
				</div>
			</template>
		</FwbModal>
	</div>
</template>
