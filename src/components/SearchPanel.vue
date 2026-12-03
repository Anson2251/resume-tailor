<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue'
import { NButton, NHighlight, NInput, NModal } from 'naive-ui'
import type { InputInst } from 'naive-ui'
import type { Job, MasterResume } from '../data/types'
import { searchWorkspace } from '../data/search'

const props = defineProps<{
	jobs: Job[]
	master: MasterResume
}>()

const emit = defineEmits<{
	(e: 'close'): void
	(e: 'select-profile', id: string): void
	(e: 'select-note', id: string): void
}>()

type Tab = 'all' | 'profiles' | 'notes'

const query = ref('')
const tab = ref<Tab>('all')
const inputRef = ref<InputInst | null>(null)

const result = computed(() => searchWorkspace(props.jobs, props.master, query.value))
const trimmed = computed(() => query.value.trim())

const visibleHits = computed(() => {
	if (tab.value === 'profiles') return result.value.profiles
	if (tab.value === 'notes') return result.value.notes
	return result.value.all
})

const MAX_FIELDS_PER_CARD = 4

onMounted(async () => {
	await nextTick()
	inputRef.value?.focus()
})

/** The panel is mounted by the parent while open; any close request unmounts it. */
function onShowChange(show: boolean): void {
	if (!show) emit('close')
}

function openHit(kind: 'profile' | 'note', id: string): void {
	if (kind === 'profile') emit('select-profile', id)
	else emit('select-note', id)
}
</script>

<template>
	<NModal
		:show="true"
		preset="card"
		:bordered="false"
		:style="{ width: 'min(896px, calc(100vw - 32px))' }"
		:content-style="{ maxHeight: '70vh', overflowY: 'auto' }"
		@update:show="onShowChange"
	>
		<template #header>
			<h3 class="text-base font-semibold text-heading">Search notes &amp; profiles</h3>
		</template>
		<div class="flex flex-col gap-3">
			<NInput
				ref="inputRef"
				v-model:value="query"
				clearable
				placeholder="Search profiles and notes… (e.g. Vue, Acme, cover letter)"
				:input-props="{ 'aria-label': 'Search notes and profiles', spellcheck: false }"
			/>

			<div
				v-if="trimmed && visibleHits.length"
				class="flex gap-1 border-b border-default"
				role="tablist"
				aria-label="Search result types"
			>
				<button
					type="button"
					role="tab"
					:aria-selected="tab === 'all'"
					class="rounded-t-lg px-3 py-1.5 text-[13px] font-medium transition"
					:class="tab === 'all' ? 'bg-neutral-tertiary text-heading' : 'text-body-subtle hover:text-heading'"
					@click="tab = 'all'"
				>
					All · {{ result.all.length }}
				</button>
				<button
					type="button"
					role="tab"
					:aria-selected="tab === 'profiles'"
					class="rounded-t-lg px-3 py-1.5 text-[13px] font-medium transition"
					:class="tab === 'profiles' ? 'bg-neutral-tertiary text-heading' : 'text-body-subtle hover:text-heading'"
					@click="tab = 'profiles'"
				>
					Profiles · {{ result.profiles.length }}
				</button>
				<button
					type="button"
					role="tab"
					:aria-selected="tab === 'notes'"
					class="rounded-t-lg px-3 py-1.5 text-[13px] font-medium transition"
					:class="tab === 'notes' ? 'bg-neutral-tertiary text-heading' : 'text-body-subtle hover:text-heading'"
					@click="tab = 'notes'"
				>
					Notes · {{ result.notes.length }}
				</button>
			</div>

			<div
				v-if="!trimmed"
				class="rounded-lg bg-neutral-tertiary p-24 text-center text-sm text-body-subtle grid place-content-center"
			>
				Type to search across job profiles (headline, company, summary, job description, cover letter, resume content)
				and notebook notes.
			</div>
			<div
				v-else-if="!visibleHits.length"
				class="rounded-lg border border-dashed border-default p-24 text-center text-sm text-body-subtle"
			>
				No matches for “{{ trimmed }}”{{ tab !== 'all' ? ' in this tab' : '' }}. Try fewer words.
			</div>
			<ul v-else class="flex max-h-[65vh] flex-col gap-2 overflow-y-auto pr-0.5">
				<li
					v-for="hit in visibleHits"
					:key="`${hit.kind}:${hit.id}`"
					class="rounded-lg border border-default bg-neutral-primary p-3 transition hover:border-brand-subtle"
				>
					<div class="flex items-start justify-between gap-2">
						<div class="min-w-0">
							<p class="truncate text-sm font-semibold text-heading">{{ hit.title }}</p>
							<p class="mt-0.5 text-xs text-body-subtle">
								<span
									class="mr-1.5 inline-block rounded-full px-1.5 py-px text-[11px] font-medium"
									:class="
										hit.kind === 'profile' ? 'bg-brand-softer text-heading' : 'bg-neutral-tertiary text-body-subtle'
									"
								>
									{{ hit.kind === 'profile' ? 'Profile' : 'Note' }}
								</span>
								{{ hit.subtitle }} · {{ hit.totalMatches }}
								{{ hit.totalMatches === 1 ? 'match' : 'matches' }}
							</p>
						</div>
						<NButton size="tiny" quaternary class="shrink-0" @click="openHit(hit.kind, hit.id)">
							{{ hit.kind === 'profile' ? 'Open profile →' : 'Open note →' }}
						</NButton>
					</div>
					<div v-if="hit.kind === 'profile' && hit.meta.length" class="mt-2 grid grid-cols-1 gap-2 sm:grid-cols-2">
						<div v-for="m in hit.meta" :key="m.key" class="rounded-md bg-neutral-tertiary/60 px-2.5 py-1.5">
							<p class="text-[11px] font-semibold tracking-wide text-body-subtle uppercase">{{ m.label }}</p>
							<p class="mt-0.5 text-[13px] break-words text-body">
								<NHighlight
									v-if="m.segments"
									:text="m.text"
									:patterns="m.patterns"
									highlight-class="rounded bg-yellow-200 px-px text-inherit dark:bg-yellow-600/60"
								/>
								<span v-else>{{ m.value }}</span>
							</p>
						</div>
					</div>
					<div class="mt-2 flex flex-col gap-1.5">
						<div
							v-for="field in hit.fields.slice(0, MAX_FIELDS_PER_CARD)"
							:key="field.key"
							class="rounded-md bg-neutral-tertiary/60 px-2.5 py-1.5"
						>
							<p class="text-[11px] font-semibold tracking-wide text-body-subtle uppercase">{{ field.label }}</p>
							<p class="mt-0.5 text-[13px] break-words whitespace-pre-wrap text-body">
								<span v-if="field.truncatedBefore" aria-hidden="true">…</span
								><NHighlight
									:text="field.text"
									:patterns="field.patterns"
									highlight-class="rounded bg-yellow-200 px-px text-inherit dark:bg-yellow-600/60"
								/><span v-if="field.truncatedAfter" aria-hidden="true">…</span>
							</p>
						</div>
						<p v-if="hit.fields.length > MAX_FIELDS_PER_CARD" class="text-xs text-body-subtle">
							+ {{ hit.fields.length - MAX_FIELDS_PER_CARD }} more
							{{ hit.fields.length - MAX_FIELDS_PER_CARD === 1 ? 'section' : 'sections' }} matched
						</p>
					</div>
				</li>
			</ul>
		</div>
	</NModal>
</template>
