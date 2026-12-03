<script setup lang="ts">
import { computed } from 'vue'
import { NInput, NSelect, NSwitch } from 'naive-ui'
import { defaultCredentialLine } from '../data/letter'
import type { Job, MasterResume } from '../data/types'

const props = defineProps<{
	job: Job
	master: MasterResume
}>()

const letter = computed(() => props.job.letter)
const credentialPlaceholder = computed(
	() => defaultCredentialLine(props.master) || 'e.g. B.S. Candidate | State University',
)

const dateOptions = [
	{ label: 'Today (auto)', value: 'auto' },
	{ label: 'Custom', value: 'custom' },
]
</script>

<template>
	<div class="flex flex-col gap-5">
		<section
			class="rounded-xl border border-default bg-neutral-primary-medium p-4 shadow-md dark:shadow-lg dark:shadow-black/60"
		>
			<h2 class="mb-3 text-sm font-bold tracking-widest text-body-subtle uppercase">Recipient</h2>
			<div class="flex flex-col gap-3">
				<label class="block">
					<span class="mb-1.5 block text-[13px] font-medium text-heading">Hiring division</span>
					<NInput v-model:value="letter.recipientTitle" placeholder="Hiring Team" />
				</label>
				<label class="block">
					<span class="mb-1.5 block text-[13px] font-medium text-heading">Address</span>
					<NInput
						v-model:value="letter.recipientAddress"
						type="textarea"
						:rows="2"
						placeholder="Company street, city…"
					/>
				</label>
			</div>
		</section>

		<section
			class="rounded-xl border border-default bg-neutral-primary-medium p-4 shadow-md dark:shadow-lg dark:shadow-black/60"
		>
			<h2 class="mb-3 text-sm font-bold tracking-widest text-body-subtle uppercase">Subject</h2>
			<div class="flex flex-col gap-3">
				<label class="block">
					<span class="mb-1.5 block text-[13px] font-medium text-heading">Job title</span>
					<NInput v-model:value="letter.jobTitle" :placeholder="job.jobTitleTarget || 'Role'" />
				</label>
				<label class="block">
					<span class="mb-1.5 block text-[13px] font-medium text-heading">Posting number (optional)</span>
					<NInput v-model:value="letter.postingNumber" placeholder="REQ-1234" />
				</label>
				<div class="flex w-fit cursor-pointer items-center gap-2" @click="letter.showReLine = !letter.showReLine">
					<NSwitch v-model:value="letter.showReLine" size="small" aria-label="Show “Re:” subject line" @click.stop />
					<span class="text-[13px] font-medium text-heading">Show “Re:” subject line</span>
				</div>
			</div>
		</section>

		<section
			class="rounded-xl border border-default bg-neutral-primary-medium p-4 shadow-md dark:shadow-lg dark:shadow-black/60"
		>
			<h2 class="mb-3 text-sm font-bold tracking-widest text-body-subtle uppercase">Letter</h2>
			<label class="block">
				<span class="sr-only">Letter body</span>
				<NInput
					v-model:value="letter.body"
					type="textarea"
					:rows="12"
					:input-props="{ class: 'font-mono' }"
					placeholder="The agent drafts here — or write it yourself (markdown)."
				/>
			</label>
		</section>

		<section
			class="rounded-xl border border-default bg-neutral-primary-medium p-4 shadow-md dark:shadow-lg dark:shadow-black/60"
		>
			<h2 class="mb-3 text-sm font-bold tracking-widest text-body-subtle uppercase">Signature &amp; date</h2>
			<div class="flex flex-col gap-3">
				<label class="block">
					<span class="mb-1.5 block text-[13px] font-medium text-heading">Sign-off</span>
					<NInput v-model:value="letter.signoff" placeholder="Sincerely," />
				</label>
				<label class="block">
					<span class="mb-1.5 block text-[13px] font-medium text-heading">Credential line</span>
					<NInput v-model:value="letter.credentialLine" :placeholder="credentialPlaceholder" />
				</label>
				<div class="flex items-end gap-3">
					<div class="w-44 shrink-0">
						<span class="mb-1.5 block text-[13px] font-medium text-heading">Date</span>
						<NSelect v-model:value="letter.dateMode" :options="dateOptions" aria-label="Date" />
					</div>
					<label v-if="letter.dateMode === 'custom'" class="block min-w-0 flex-1">
						<span class="sr-only">Custom date</span>
						<NInput v-model:value="letter.dateCustom" placeholder="September 24, 2026" />
					</label>
				</div>
				<p class="text-xs text-body-subtle">
					Signed as {{ master.contact.fullName || 'your master name' }} — update the name in the Resume form.
				</p>
			</div>
		</section>
	</div>
</template>
