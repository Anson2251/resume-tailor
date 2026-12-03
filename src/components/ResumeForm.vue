<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watchEffect } from 'vue'
import { NCheckbox, NInput } from 'naive-ui'
import RepeatableList from './RepeatableList.vue'
import FormNav from './FormNav.vue'
import {
	CUSTOM_FIELD_LABELS,
	CUSTOM_ITEM_FIELDS,
	DEFAULT_SECTION_ORDER,
	SECTION_FIELD_LABELS,
	SECTION_FIELDS,
	customSectionTitle,
	isSectionKey,
	readField,
	writeField,
} from '../data/resume'
import type { ContentItem, CustomItem, CustomSection, MasterResume, OverridePatch, Profile } from '../data/types'

// The shared master content is edited here; the active profile decides what
// shows, in which order, and can override individual fields.
const master = defineModel<MasterResume>({ required: true })
const props = defineProps<{
	profile: Profile
	/** True when the active profile is the master: item edits change the shared
	 * content directly instead of creating per-profile overrides. */
	editMaster?: boolean
}>()
const emit = defineEmits<{
	add: [payload: { key: string }]
	remove: [payload: { key: string; id: string }]
}>()

const add = (key: string): void => emit('add', { key })
const remove = (key: string, id: string): void => emit('remove', { key, id })

// The anchor rail is teleported to <body> so the pane's scroll/overflow
// boundary cannot clip its hover list. It stays pinned beside the card
// column: measure that column and offset the fixed rail to its left.
const cardsRef = ref<HTMLElement | null>(null)
const navLeft = ref(16)
let navObserver: ResizeObserver | null = null

function updateNavLeft(): void {
	const rect = cardsRef.value?.getBoundingClientRect()
	if (!rect) return
	// Rail is ~40px wide; 12px gap keeps its popup starting at the cards' edge.
	navLeft.value = Math.max(8, Math.round(rect.left - 52))
}

onMounted(() => {
	updateNavLeft()
	void nextTick(updateNavLeft)
	navObserver = new ResizeObserver(updateNavLeft)
	if (cardsRef.value) navObserver.observe(cardsRef.value)
	window.addEventListener('resize', updateNavLeft)
})

onBeforeUnmount(() => {
	navObserver?.disconnect()
	window.removeEventListener('resize', updateNavLeft)
})

// The form mirrors the resume: Tailoring (summary) + repeatable sections render
// in the profile's section order. Contact stays pinned at the top — it is shared
// on every profile, not a resume body section. Hidden sections stay editable here.
const sectionOrder = computed<string[]>(() => {
	const known = new Set<string>(['summary', 'experience', 'projects', 'education', 'skills'])
	for (const s of master.value.customSections || []) known.add(s.id)
	const ids = (props.profile.sections || []).map((s) => s.id).filter((id) => known.has(id))
	for (const id of DEFAULT_SECTION_ORDER) if (!ids.includes(id)) ids.push(id)
	for (const s of master.value.customSections || []) if (!ids.includes(s.id)) ids.push(s.id)
	return ids
})

const customSection = (sid: string): CustomSection | undefined =>
	(master.value.customSections || []).find((s) => s.id === sid)
const customItems = (sid: string): CustomItem[] => customSection(sid)?.items || []

function customTitle(sid: string): string {
	const entry = props.profile.sections?.find((s) => s.id === sid)
	return customSectionTitle(customSection(sid), entry)
}

// Every custom section needs a view entry on this profile (holds shown ids).
// normalizeWorkspace guarantees this on load; this covers sections created
// at runtime before any other write touches the profile.
watchEffect(() => {
	const custom = (props.profile.view.custom ??= {})
	for (const s of master.value.customSections || []) custom[s.id] ??= (s.items || []).map((item) => item.id)
})

// The master profile has no overrides.
const overrides = computed(() => (props.editMaster ? {} : props.profile.overrides))

const readOverrides = (): Record<string, OverridePatch> => props.profile.overrides || {}

function ensureOverrides(): Record<string, OverridePatch> {
	if (!props.profile.overrides) props.profile.overrides = {}
	return props.profile.overrides
}

function setField(item: ContentItem, field: string, value: string | boolean): void {
	const map = ensureOverrides()
	const existing = map[item.id]
	if (value === readField(item, field)) {
		// Back to the master value — drop the override so it follows master again.
		if (!existing) return
		delete existing[field]
		if (!Object.keys(existing).length) delete map[item.id]
		return
	}
	map[item.id] = { ...existing, [field]: value }
}

/**
 * Per-item field accessor for v-model. On the master profile it reads and writes
 * the shared content directly; on other profiles it reads the overlay when one is
 * present (otherwise the master value) and writes copy-on-write overrides.
 * User-created sections use the generic heading/sub/dates/body fields.
 */
// `Record<string, any>` keeps template v-models untyped (text inputs, checkboxes).
function fieldModel(item: ContentItem, section: string): Record<string, any> {
	const fields = isSectionKey(section) ? SECTION_FIELDS[section] : CUSTOM_ITEM_FIELDS
	const model: Record<string, any> = {}
	for (const field of fields) {
		Object.defineProperty(model, field, {
			enumerable: true,
			get: () =>
				props.editMaster ? readField(item, field) : (readOverrides()[item.id]?.[field] ?? readField(item, field)),
			set: (value: string | boolean) => {
				if (props.editMaster) writeField(item, field, value)
				else setField(item, field, value)
			},
		})
	}
	return model
}

function resetOverrides(id: string): void {
	if (props.editMaster) return
	if (props.profile.overrides) delete props.profile.overrides[id]
}

/**
 * Push this profile's tailored override back into the shared Master, then
 * drop the override (it now matches Master, so it follows it again).
 */
function applyToMaster(id: string): void {
	if (props.editMaster) return
	const patch = props.profile.overrides?.[id]
	if (!patch) return
	const item = findMasterItem(id)
	if (!item) return
	for (const [field, value] of Object.entries(patch)) writeField(item, field, value)
	delete props.profile.overrides[id]
}

function findMasterItem(id: string): ContentItem | undefined {
	for (const key of ['experience', 'projects', 'education', 'skills'] as const) {
		const found = master.value[key].find((item) => item.id === id)
		if (found) return found
	}
	for (const section of master.value.customSections || []) {
		const found = (section.items || []).find((item) => item.id === id)
		if (found) return found
	}
	return undefined
}
</script>

<template>
	<div class="flex items-start gap-3">
		<!-- Teleported to <body> by FormNav; fixed beside the card column. -->
		<Teleport to="body">
			<FormNav :profile="profile" :master="master" :accent="profile.accent" :left="navLeft" />
		</Teleport>

		<div ref="cardsRef" class="min-w-0 flex-1 space-y-4">
			<!-- Contact information (always on top: shared on every profile) -->
			<section
				id="form-section-contact"
				class="scroll-mt-[150px] rounded-xl border border-default bg-neutral-primary-medium p-5 shadow-md dark:shadow-lg dark:shadow-black/60"
			>
				<div class="flex items-baseline justify-between gap-3">
					<h2 class="text-sm font-bold tracking-widest text-body-subtle uppercase">Contact Information</h2>
					<span class="shrink-0 text-xs text-body-subtle">shared on every profile</span>
				</div>
				<div class="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-2">
					<label class="block">
						<span class="mb-1.5 block text-[13px] font-medium text-heading">Full name</span>
						<NInput v-model:value="master.contact.fullName" placeholder="Bob Smith" />
					</label>
					<label class="block">
						<span class="mb-1.5 block text-[13px] font-medium text-heading">Email</span>
						<NInput
							v-model:value="master.contact.email"
							placeholder="you@example.com"
							:input-props="{ type: 'email' }"
						/>
					</label>
					<label class="block">
						<span class="mb-1.5 block text-[13px] font-medium text-heading">Phone</span>
						<NInput
							v-model:value="master.contact.phone"
							placeholder="+33 6 12 34 56 78"
							:input-props="{ type: 'tel' }"
						/>
					</label>
					<label class="block">
						<span class="mb-1.5 block text-[13px] font-medium text-heading">Location</span>
						<NInput v-model:value="master.contact.location" placeholder="City, Country" />
					</label>
					<label class="block">
						<span class="mb-1.5 block text-[13px] font-medium text-heading">Website</span>
						<NInput v-model:value="master.contact.website" placeholder="your-site.dev" />
					</label>
					<label class="block">
						<span class="mb-1.5 block text-[13px] font-medium text-heading">LinkedIn</span>
						<NInput v-model:value="master.contact.linkedin" placeholder="linkedin.com/in/username" />
					</label>
				</div>
			</section>

			<!-- Everything below follows the profile's section order (Sections panel). -->
			<template v-for="sid in sectionOrder" :key="sid">
				<!-- Job title + summary: tailored per profile -->
				<section
					v-if="sid === 'summary'"
					id="form-section-summary"
					class="scroll-mt-[150px] rounded-xl border border-brand-subtle bg-neutral-primary-medium p-5 shadow-md dark:shadow-lg dark:shadow-black/60"
				>
					<div class="flex items-baseline justify-between gap-3">
						<h2 class="text-sm font-bold tracking-widest text-fg-brand uppercase">Tailoring</h2>
						<span class="shrink-0 text-xs text-fg-brand">
							{{ editMaster ? 'master · items edit shared content' : `saved on “${props.profile.name}” only` }}
						</span>
					</div>
					<div class="mt-4 space-y-3">
						<template v-if="editMaster">
							<p class="text-[13px] text-body-subtle">
								Master holds the shared content — it has no tailored headline or summary. Those live on each job
								profile, where the agent tailors them from this content.
							</p>
						</template>
						<template v-else>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Job title (this profile)</span>
								<NInput v-model:value="profile.title" placeholder="Frontend Engineer" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">
									Professional summary (this profile · markdown)
								</span>
								<NInput
									v-model:value="profile.summary"
									type="textarea"
									:rows="5"
									placeholder="**Frontend engineer** with 5 years…&#10;&#10;- Shipped a design system used by 4 teams&#10;- Cut page load by **45%**"
								/>
							</label>
						</template>
						<p class="text-xs text-body-subtle">
							Long-form fields (summary, achievements, highlights, details) render as
							<strong class="font-semibold">markdown</strong> — use
							<code class="rounded bg-neutral-tertiary px-1">-</code> for bullets,
							<code class="rounded bg-neutral-tertiary px-1">**bold**</code>,
							<code class="rounded bg-neutral-tertiary px-1">*italic*</code>,
							<code class="rounded bg-neutral-tertiary px-1">[links](url)</code>.
							<template v-if="editMaster">
								This is the <strong class="font-semibold">master</strong> profile: item content edits change the shared
								content that every profile inherits.
							</template>
							<template v-else>
								Edits are <strong class="font-semibold">saved on this profile only</strong>; other profiles keep the
								master wording.
							</template>
						</p>
					</div>
				</section>

				<!-- Experience -->
				<RepeatableList
					v-else-if="sid === 'experience'"
					section-id="form-section-experience"
					title="Experience"
					add-label="Add experience"
					:items="master.experience"
					:can-remove="master.experience.length > 1"
					:overrides="overrides"
					:field-labels="SECTION_FIELD_LABELS.experience"
					v-model:order="profile.view.experience"
					@add="add('experience')"
					@remove="remove('experience', $event)"
					@reset="resetOverrides"
					@apply="applyToMaster"
				>
					<template #heading="{ item, index }">
						{{
							item.role || item.company
								? `${item.role || 'New role'}${item.company ? ` · ${item.company}` : ''}`
								: `Position ${index + 1}`
						}}
					</template>
					<template #fields="{ item }">
						<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Role</span>
								<NInput v-model:value="fieldModel(item, 'experience').role" placeholder="Senior Frontend Engineer" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Company</span>
								<NInput v-model:value="fieldModel(item, 'experience').company" placeholder="Acme Corp" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Location</span>
								<NInput v-model:value="fieldModel(item, 'experience').location" placeholder="Remote" />
							</label>
							<div class="grid grid-cols-2 gap-3">
								<label class="block">
									<span class="mb-1.5 block text-[13px] font-medium text-heading">Start</span>
									<NInput v-model:value="fieldModel(item, 'experience').startDate" placeholder="Jan 2022" />
								</label>
								<label class="block">
									<span class="mb-1.5 block text-[13px] font-medium text-heading">End</span>
									<NInput
										v-model:value="fieldModel(item, 'experience').endDate"
										:disabled="fieldModel(item, 'experience').current"
										placeholder="Dec 2023"
									/>
								</label>
							</div>
							<div class="sm:col-span-2">
								<NCheckbox v-model:checked="fieldModel(item, 'experience').current" label="I currently work here" />
							</div>
							<label class="block sm:col-span-2">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Achievements (markdown)</span>
								<NInput
									v-model:value="fieldModel(item, 'experience').bullets"
									type="textarea"
									:rows="5"
									placeholder="- Shipped X, improving Y by **Z%**&#10;- Led …&#10;- Built …"
								/>
							</label>
						</div>
					</template>
				</RepeatableList>

				<!-- Projects -->
				<RepeatableList
					v-else-if="sid === 'projects'"
					section-id="form-section-projects"
					title="Projects"
					add-label="Add project"
					:items="master.projects"
					:can-remove="master.projects.length > 1"
					:overrides="overrides"
					:field-labels="SECTION_FIELD_LABELS.projects"
					v-model:order="profile.view.projects"
					@add="add('projects')"
					@remove="remove('projects', $event)"
					@reset="resetOverrides"
					@apply="applyToMaster"
				>
					<template #heading="{ item, index }">{{ item.name || `Project ${index + 1}` }}</template>
					<template #fields="{ item }">
						<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Project name</span>
								<NInput v-model:value="fieldModel(item, 'projects').name" placeholder="Portfolio Site" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Link</span>
								<NInput v-model:value="fieldModel(item, 'projects').link" placeholder="github.com/you/project" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Technologies</span>
								<NInput v-model:value="fieldModel(item, 'projects').tech" placeholder="Vue 3, Tailwind CSS" />
							</label>
							<div class="grid grid-cols-2 gap-3">
								<label class="block">
									<span class="mb-1.5 block text-[13px] font-medium text-heading">Start</span>
									<NInput v-model:value="fieldModel(item, 'projects').startDate" placeholder="2023" />
								</label>
								<label class="block">
									<span class="mb-1.5 block text-[13px] font-medium text-heading">End</span>
									<NInput v-model:value="fieldModel(item, 'projects').endDate" placeholder="2024" />
								</label>
							</div>
							<label class="block sm:col-span-2">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Highlights (markdown)</span>
								<NInput
									v-model:value="fieldModel(item, 'projects').bullets"
									type="textarea"
									:rows="4"
									placeholder="- What it does, your role, outcome…&#10;- [Repo](https://github.com/you/project)"
								/>
							</label>
						</div>
					</template>
				</RepeatableList>

				<!-- Education -->
				<RepeatableList
					v-else-if="sid === 'education'"
					section-id="form-section-education"
					title="Education"
					add-label="Add education"
					:items="master.education"
					:can-remove="master.education.length > 1"
					:overrides="overrides"
					:field-labels="SECTION_FIELD_LABELS.education"
					v-model:order="profile.view.education"
					@add="add('education')"
					@remove="remove('education', $event)"
					@reset="resetOverrides"
					@apply="applyToMaster"
				>
					<template #heading="{ item, index }">
						{{ item.school || `School ${index + 1}` }}{{ item.degree ? ` · ${item.degree}` : '' }}
					</template>
					<template #fields="{ item }">
						<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">School</span>
								<NInput v-model:value="fieldModel(item, 'education').school" placeholder="State University" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Degree</span>
								<NInput v-model:value="fieldModel(item, 'education').degree" placeholder="B.S." />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Field of study</span>
								<NInput v-model:value="fieldModel(item, 'education').field" placeholder="Computer Science" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">GPA (optional)</span>
								<NInput v-model:value="fieldModel(item, 'education').gpa" placeholder="3.8" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Start year</span>
								<NInput v-model:value="fieldModel(item, 'education').startDate" placeholder="2016" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">End year</span>
								<NInput v-model:value="fieldModel(item, 'education').endDate" placeholder="2020" />
							</label>
							<label class="block sm:col-span-2">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Details (markdown, optional)</span>
								<NInput
									v-model:value="fieldModel(item, 'education').details"
									type="textarea"
									:rows="3"
									placeholder="Honors, coursework… or a [link](https://…)"
								/>
							</label>
						</div>
					</template>
				</RepeatableList>

				<!-- Skills -->
				<RepeatableList
					v-else-if="sid === 'skills'"
					section-id="form-section-skills"
					title="Skills"
					add-label="Add skill group"
					:items="master.skills"
					:can-remove="master.skills.length > 1"
					:overrides="overrides"
					:field-labels="SECTION_FIELD_LABELS.skills"
					v-model:order="profile.view.skills"
					@add="add('skills')"
					@remove="remove('skills', $event)"
					@reset="resetOverrides"
					@apply="applyToMaster"
				>
					<template #heading="{ item, index }">{{ item.category || `Skill group ${index + 1}` }}</template>
					<template #fields="{ item }">
						<div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
							<label class="block sm:col-span-1">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Category</span>
								<NInput v-model:value="fieldModel(item, 'skills').category" placeholder="Languages" />
							</label>
							<label class="block sm:col-span-2">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Skills · comma separated</span>
								<NInput
									v-model:value="fieldModel(item, 'skills').items"
									placeholder="JavaScript, TypeScript, HTML, CSS"
								/>
							</label>
						</div>
					</template>
				</RepeatableList>

				<!-- User-created section -->
				<RepeatableList
					v-else
					:section-id="`form-section-${sid}`"
					:title="customTitle(sid)"
					add-label="Add item"
					:items="customItems(sid)"
					:can-remove="customItems(sid).length > 1"
					:overrides="overrides"
					:field-labels="CUSTOM_FIELD_LABELS"
					v-model:order="profile.view.custom[sid]"
					@add="add(sid)"
					@remove="remove(sid, $event)"
					@reset="resetOverrides"
					@apply="applyToMaster"
				>
					<template #heading="{ item, index }">{{ item.heading || `Item ${index + 1}` }}</template>
					<template #fields="{ item }">
						<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Heading</span>
								<NInput v-model:value="fieldModel(item, sid).heading" placeholder="AWS Certified Solutions Architect" />
							</label>
							<label class="block">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Dates</span>
								<NInput v-model:value="fieldModel(item, sid).dates" placeholder="2024" />
							</label>
							<label class="block sm:col-span-2">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Subtitle</span>
								<NInput v-model:value="fieldModel(item, sid).sub" placeholder="Amazon Web Services" />
							</label>
							<label class="block sm:col-span-2">
								<span class="mb-1.5 block text-[13px] font-medium text-heading">Details (markdown, optional)</span>
								<NInput
									v-model:value="fieldModel(item, sid).body"
									type="textarea"
									:rows="3"
									placeholder="- Credential ID …&#10;- [Verify](https://…)"
								/>
							</label>
						</div>
					</template>
				</RepeatableList>
			</template>
		</div>
	</div>
</template>
