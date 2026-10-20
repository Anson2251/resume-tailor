<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { FwbModal } from 'flowbite-vue'
import type { Job, MasterResume } from '../data/types'
import { searchWorkspace } from '../data/search'
import SearchHighlight from './SearchHighlight.vue'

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
const inputRef = ref<HTMLInputElement | null>(null)

const result = computed(() => searchWorkspace(props.jobs, props.master, query.value))
const trimmed = computed(() => query.value.trim())

const visibleHits = computed(() => {
	if (tab.value === 'profiles') return result.value.profiles
	if (tab.value === 'notes') return result.value.notes
	return result.value.all
})

const MAX_FIELDS_PER_CARD = 4

onMounted(() => {
	inputRef.value?.focus()
})

function openHit(kind: 'profile' | 'note', id: string): void {
	if (kind === 'profile') emit('select-profile', id)
	else emit('select-note', id)
}
</script>

<template>
	<FwbModal size="4xl" @close="emit('close')">
		<template #header>
			<h3 class="text-base font-semibold text-heading">Search notes &amp; profiles</h3>
		</template>
		<template #body>
			<div class="flex flex-col gap-3">
				<input
					ref="inputRef"
					v-model="query"
					type="search"
					placeholder="Search profiles and notes… (e.g. Vue, Acme, cover letter)"
					aria-label="Search notes and profiles"
					class="w-full rounded-lg border border-default bg-neutral-primary px-3 py-2 text-sm text-heading placeholder:text-body-subtle focus:border-brand focus:outline-none"
				/>

				<div v-if="trimmed && visibleHits.length" class="flex gap-1 border-b border-default" role="tablist" aria-label="Search result types">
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

				<div v-if="!trimmed" class="rounded-lg bg-neutral-tertiary p-24 text-center text-sm text-body-subtle grid place-content-center">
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
							<button
								type="button"
								class="shrink-0 rounded-lg px-2 py-1 text-xs font-medium text-body-subtle transition select-none hover:bg-neutral-tertiary hover:text-heading"
								@click="openHit(hit.kind, hit.id)"
							>
								{{ hit.kind === 'profile' ? 'Open profile →' : 'Open note →' }}
							</button>
						</div>
						<div v-if="hit.kind === 'profile' && hit.meta.length" class="mt-2 grid grid-cols-1 gap-2 sm:grid-cols-2">
							<div v-for="m in hit.meta" :key="m.key" class="rounded-md bg-neutral-tertiary/60 px-2.5 py-1.5">
								<p class="text-[11px] font-semibold tracking-wide text-body-subtle uppercase">{{ m.label }}</p>
								<p class="mt-0.5 text-[13px] break-words text-body">
									<SearchHighlight v-if="m.segments" :segments="m.segments" />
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
									><SearchHighlight :segments="field.segments" /><span v-if="field.truncatedAfter" aria-hidden="true"
										>…</span
									>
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
		</template>
	</FwbModal>
</template>
