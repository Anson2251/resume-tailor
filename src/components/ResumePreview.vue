<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { getScroll, setScroll } from '../data/panelUi'
import { Icon } from '@vicons/utils'
import ModernTemplate from './templates/ModernTemplate.vue'
import ClassicTemplate from './templates/ClassicTemplate.vue'
import MinimalTemplate from './templates/MinimalTemplate.vue'
import CompactTemplate from './templates/CompactTemplate.vue'
import { NButton, NInput, NPopover, NSelect, NSwitch } from 'naive-ui'
import { confirmDialog } from '../data/dialogs'
import {
	ACCENTS,
	COLUMNS,
	CUSTOM_FONT_PREFIX,
	FONTS,
	PAPER_SIZES,
	TEMPLATES,
	customFontFamily,
	fontLabel,
	fontStack,
	isCustomFont,
	paperSizeLabel,
	MAX_DENSITY,
	MIN_DENSITY,
	normalizeDensity,
	sanitizeFontFamily,
} from '../data/options'
import { SECTION_IDS, blankSections, sectionLabel } from '../data/resume'
import type { PreviewResume, SectionEntry } from '../data/types'
import {
	Add16Regular,
	ArrowDown16Regular,
	ArrowReset20Regular,
	ArrowUp16Regular,
	Checkmark16Regular,
	Color16Regular,
	Dismiss16Regular,
	Document16Regular,
	AlignSpaceAroundHorizontal20Regular,
	List16Regular,
	PaintBrush16Regular,
	ReOrderDotsVertical16Regular,
	TextColumnTwo20Regular,
	TextFont16Regular,
	Shapes16Regular,
	ZoomIn16Regular,
	ZoomOut16Regular,
} from '../data/icons'

const props = defineProps<{
	resume: PreviewResume
	/** panelUi key: preview scroll survives pane/tab switches. */
	scrollKey?: string
}>()

const template = defineModel<string>('template', { default: 'modern' })
const accent = defineModel<string>('accent', { default: '#4f46e5' })
const font = defineModel<string>('font', { default: 'sans' })
const customFont = ref(isCustomFont(font.value) ? customFontFamily(font.value) : '')
const customOpen = ref(isCustomFont(font.value))
let customFontTimer: ReturnType<typeof setTimeout> | null = null

function cancelCustomFont(): void {
	if (customFontTimer) {
		clearTimeout(customFontTimer)
		customFontTimer = null
	}
}

watch(font, (value) => {
	if (isCustomFont(value)) {
		const family = customFontFamily(value)
		if (sanitizeFontFamily(customFont.value) !== family) customFont.value = family
		customOpen.value = true
	} else {
		customOpen.value = false
		cancelCustomFont()
	}
})

// Debounced autosave: no Apply button. Enter/blur commit immediately.
watch(customFont, () => {
	if (!customOpen.value) return
	cancelCustomFont()
	customFontTimer = setTimeout(applyCustomFont, 400)
})

function selectPreset(id: string): void {
	cancelCustomFont()
	customOpen.value = false
	font.value = id
}

function openCustomFont(): void {
	customOpen.value = true
	if (isCustomFont(font.value)) customFont.value = customFontFamily(font.value)
}

function applyCustomFont(): void {
	cancelCustomFont()
	const family = sanitizeFontFamily(customFont.value)
	if (!family) return
	font.value = `${CUSTOM_FONT_PREFIX}${family}`
}

onBeforeUnmount(cancelCustomFont)
const columns = defineModel<number>('columns', { default: 1 })
const density = defineModel<number>('density', { default: 1 })
const paperSize = defineModel<string>('paperSize', { default: 'a4' })
const sections = defineModel<SectionEntry[]>('sections', { default: () => blankSections() })

const emit = defineEmits<{
	(e: 'add-section'): void
	(e: 'delete-section', id: string): void
}>()

/** Built-in sections can only be hidden; user-created ones can be deleted. */
const isCustomSection = (id: string): boolean => !SECTION_IDS.includes(id)

// Toolbar overlays. They are closed on `beforeprint` because Naive teleports
// overlay content to <body>, outside the print-hidden toolbar wrapper, and the
// printed page must stay exactly the document.
const styleOpen = ref(false)
const sectionsOpen = ref(false)

/** Match the previous dropdown panels: 16px of panel padding, not Naive's 8px/14px. */
const popoverThemeOverrides = { padding: '16px' }

/**
 * Naive buttons are fixed-height and center their content. A font row shows two
 * lines (name + hint) with the check trailing on the right, so it needs an auto
 * height, inside padding and a spread-out row.
 */
const fontRowStyle = {
	height: '40px',
	minHeight: '40px',
	padding: '4px 10px',
	justifyContent: 'space-between',
	boxSizing: 'border-box',
	lineHeight: '1.2',
}

const templateOptions = computed(() => TEMPLATES.map((t) => ({ value: t.id, label: `${t.name} — ${t.hint}` })))
const paperLabel = computed(() => paperSizeLabel(paperSize.value))
const paperHint = computed(() => PAPER_SIZES.find((p) => p.id === paperSize.value)?.hint ?? '')

const activeComponent = computed(() => {
	switch (template.value) {
		case 'classic':
			return ClassicTemplate
		case 'minimal':
			return MinimalTemplate
		case 'compact':
			return CompactTemplate
		default:
			return ModernTemplate
	}
})

// --- Sections (order / names / visibility), saved per profile ---

const visibleSectionCount = computed(() => (sections.value || []).filter((s) => s.visible !== false).length)
const sectionCount = computed(() => (sections.value || []).length)

function moveSection(id: string, delta: number): void {
	const next = [...(sections.value || [])]
	const i = next.findIndex((s) => s.id === id)
	const target = i + delta
	if (i === -1 || target < 0 || target >= next.length) return
	const [item] = next.splice(i, 1)
	next.splice(target, 0, item)
	sections.value = next
}

function toggleSection(id: string, visible: boolean): void {
	sections.value = (sections.value || []).map((s) => (s.id === id ? { ...s, visible } : s))
}

function renameSection(id: string, title: string): void {
	sections.value = (sections.value || []).map((s) => (s.id === id ? { ...s, title } : s))
}

function resetSections(): void {
	// Built-ins go back to defaults; user-created sections are kept (shown,
	// default names, column flow) so reset never destroys content.
	void confirmDialog({
		title: 'Reset sections?',
		body: 'Section order, visibility, names and layout go back to defaults. Your content is kept.',
		confirmLabel: 'Reset',
		danger: true,
	}).then((ok) => {
		if (!ok) return
		const customs = (sections.value || [])
			.filter((s) => isCustomSection(s.id))
			.map((s) => ({ ...s, title: '', visible: true, direction: 'col' as const }))
		sections.value = [...blankSections(), ...customs]
	})
}

function toggleDirection(id: string): void {
	sections.value = (sections.value || []).map((s) =>
		s.id === id ? { ...s, direction: s.direction === 'row' ? 'col' : 'row' } : s,
	)
}

const sectionDirection = (id: string): 'row' | 'col' =>
	(sections.value || []).find((s) => s.id === id)?.direction === 'row' ? 'row' : 'col'

// Drag to reorder sections.
const dragSectionId = ref<string | null>(null)
const dropSectionTarget = ref<{ id: string; position: 'before' | 'after' } | null>(null)

function onSectionDragStart(event: DragEvent, section: SectionEntry): void {
	dragSectionId.value = section.id
	dropSectionTarget.value = null
	const dt = event.dataTransfer
	if (!dt) return
	dt.effectAllowed = 'move'
	dt.setData('text/plain', section.id) // required by Firefox
}

function onSectionDragOver(event: DragEvent, section: SectionEntry): void {
	if (!dragSectionId.value || section.id === dragSectionId.value) return
	event.preventDefault()
	const dt = event.dataTransfer
	const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect()
	if (!dt || !rect) return
	dt.dropEffect = 'move'
	dropSectionTarget.value = {
		id: section.id,
		position: event.clientY < rect.top + rect.height / 2 ? 'before' : 'after',
	}
}

function onSectionDrop(event: DragEvent, section: SectionEntry): void {
	if (!dragSectionId.value) return
	event.preventDefault()
	const target = dropSectionTarget.value
	if (target && target.id === section.id) {
		const next = [...(sections.value || [])]
		const from = next.findIndex((s) => s.id === dragSectionId.value)
		if (from !== -1) {
			const [item] = next.splice(from, 1)
			let to = next.findIndex((s) => s.id === section.id)
			if (to !== -1) {
				if (target.position === 'after') to += 1
				next.splice(to, 0, item)
				sections.value = next
			}
		}
	}
	onSectionDragEnd()
}

function onSectionDragEnd(): void {
	dragSectionId.value = null
	dropSectionTarget.value = null
}

// Zoom only affects on-screen display; printing is always full-size
// (A4 or Letter, per the Style panel paper size).
// The CSS `zoom` property leaks into print, so we force it back to 1 while
// printing (belt-and-suspenders next to the `zoom: 1 !important` print rule
// in style.css, which covers the print-preview render itself).
const MIN_ZOOM = 0.3
const MAX_ZOOM = 2
const ZOOM_STEP = 0.1
const zoom = ref(1)
const isPrinting = ref(false)
const printZoom = computed(() => (isPrinting.value ? 1 : zoom.value))
const zoomPercent = computed(() => `${Math.round(zoom.value * 100)}%`)

function clampZoom(value: number): number {
	return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(value * 100) / 100))
}

function zoomIn(): void {
	zoom.value = clampZoom(zoom.value + ZOOM_STEP)
}

function zoomOut(): void {
	zoom.value = clampZoom(zoom.value - ZOOM_STEP)
}

function resetZoom(): void {
	zoom.value = 1
}

// --- Density (compactness): vertical spacing scale, saved per profile ---
const densityPercent = computed(() => `${Math.round((density.value ?? 1) * 100)}%`)

function setDensity(value: number): void {
	density.value = normalizeDensity(value)
}

function resetDensity(): void {
	density.value = 1
}

function handleBeforePrint(): void {
	styleOpen.value = false
	sectionsOpen.value = false
	isPrinting.value = true
}

function handleAfterPrint(): void {
	isPrinting.value = false
}

onMounted(() => {
	window.addEventListener('beforeprint', handleBeforePrint)
	window.addEventListener('afterprint', handleAfterPrint)
	window.addEventListener('mousemove', onViewportMouseMove)
	window.addEventListener('mouseup', onViewportMouseUp)
	printArea.value?.addEventListener('wheel', onViewportWheel, { passive: false })
	requestAnimationFrame(restorePanelScroll)
})

onBeforeUnmount(() => {
	window.removeEventListener('beforeprint', handleBeforePrint)
	window.removeEventListener('afterprint', handleAfterPrint)
	window.removeEventListener('mousemove', onViewportMouseMove)
	window.removeEventListener('mouseup', onViewportMouseUp)
	printArea.value?.removeEventListener('wheel', onViewportWheel)
})

// --- Preview viewport: drag to pan, wheel to zoom (not selectable) ---
const printArea = ref<HTMLElement | null>(null)
function restorePanelScroll(): void {
	const el = printArea.value as HTMLElement | null
	if (!el || !props.scrollKey) return
	const saved = getScroll(props.scrollKey)
	if (!saved.top && !saved.left) return
	el.scrollTop = saved.top
	el.scrollLeft = saved.left
}

function onPanelScroll(): void {
	const el = printArea.value as HTMLElement | null
	if (!el || !props.scrollKey) return
	setScroll(props.scrollKey, { top: el.scrollTop, left: el.scrollLeft })
}

const dragging = ref(false)
let dragX = 0
let dragY = 0
let dragLeft = 0
let dragTop = 0

function onViewportMouseDown(event: MouseEvent): void {
	if (event.button !== 0) return
	const el = printArea.value
	if (!el) return
	dragging.value = true
	dragX = event.clientX
	dragY = event.clientY
	dragLeft = el.scrollLeft
	dragTop = el.scrollTop
	event.preventDefault()
}

function onViewportMouseMove(event: MouseEvent): void {
	if (!dragging.value) return
	const el = printArea.value
	if (!el) return
	el.scrollLeft = dragLeft - (event.clientX - dragX)
	el.scrollTop = dragTop - (event.clientY - dragY)
}

function onViewportMouseUp(): void {
	dragging.value = false
}

function onViewportWheel(event: WheelEvent): void {
	event.preventDefault()
	const el = printArea.value
	if (!el) return
	const oldZoom = zoom.value
	const speed = event.ctrlKey ? 0.01 : 0.0015
	const next = clampZoom(oldZoom * Math.exp(-event.deltaY * speed))
	if (next === oldZoom) return
	// Keep the point under the cursor stable while scaling.
	const rect = el.getBoundingClientRect()
	const cx = event.clientX - rect.left
	const cy = event.clientY - rect.top
	const ratio = next / oldZoom
	zoom.value = next
	el.scrollLeft = (el.scrollLeft + cx) * ratio - cx
	el.scrollTop = (el.scrollTop + cy) * ratio - cy
}
</script>

<template>
	<div class="lg:flex lg:min-h-0 lg:flex-1 lg:flex-col">
		<div class="no-print mb-2 flex shrink-0 flex-wrap items-center gap-4">
			<!-- Style -->
			<NPopover
				v-model:show="styleOpen"
				trigger="click"
				placement="bottom-start"
				:show-arrow="false"
				:width="272"
				:theme-overrides="popoverThemeOverrides"
			>
				<template #trigger>
					<NButton size="small" title="Accent color and font">
						<span class="flex items-center gap-2">
							<span class="flex items-center gap-1">
								<Icon size="16"><PaintBrush16Regular /></Icon>
								Style
							</span>
							<span class="mx-1 h-4 w-px bg-current opacity-20" aria-hidden="true"></span>
							<span class="h-3.5 w-3.5 rounded-full ring-1 ring-slate-900/15" :style="{ backgroundColor: accent }" />
							<span v-if="template && font && columns">
								· {{ template[0].toUpperCase() + template.slice(1) }} · {{ fontLabel(font) }} · {{ columns }} Col(s) ·
								{{ paperLabel }} · {{ densityPercent }}
							</span>
						</span>
					</NButton>
				</template>

				<div class="space-y-4">
					<div>
						<p class="mb-2 flex items-center gap-1.5 text-xs font-semibold tracking-wide text-body-subtle uppercase">
							<Icon size="18"><Shapes16Regular /></Icon> Templates
						</p>
						<!-- Template switcher -->
						<NSelect v-model:value="template" size="small" aria-label="Resume template" :options="templateOptions" />
					</div>

					<div>
						<p class="mb-2 flex items-center gap-1.5 text-xs font-semibold tracking-wide text-body-subtle uppercase">
							<Icon size="18"><Document16Regular /></Icon> Paper size
						</p>
						<!-- Paper size -->
						<div
							class="grid grid-cols-2 items-center gap-1 rounded-lg border border-default bg-neutral-primary p-1 shadow-sm"
							role="group"
							aria-label="Paper size"
						>
							<NButton
								v-for="p in PAPER_SIZES"
								:key="p.id"
								size="small"
								block
								:title="`${p.name} (${p.hint})`"
								:quaternary="paperSize !== p.id"
								:color="paperSize === p.id ? accent : undefined"
								:text-color="paperSize === p.id ? '#ffffff' : undefined"
								:strong="paperSize === p.id"
								@click="paperSize = p.id"
							>
								{{ p.name }}
							</NButton>
						</div>
						<p class="mt-1 text-[11px] text-body-subtle">{{ paperHint }}</p>
					</div>

					<div>
						<p class="mb-2 flex items-center gap-1.5 text-xs font-semibold tracking-wide text-body-subtle uppercase">
							<Icon size="18"><TextColumnTwo20Regular /></Icon> Columns
						</p>
						<!-- Columns -->
						<div
							class="grid grid-cols-2 items-center gap-1 rounded-lg border border-default bg-neutral-primary p-1 shadow-sm"
							role="group"
							aria-label="Columns"
						>
							<NButton
								v-for="c in COLUMNS"
								:key="c"
								size="small"
								block
								:title="c === 1 ? 'Single column' : 'Two columns'"
								:quaternary="columns !== c"
								:color="columns === c ? accent : undefined"
								:text-color="columns === c ? '#ffffff' : undefined"
								:strong="columns === c"
								@click="columns = c"
							>
								{{ c }} col{{ c > 1 ? 's' : '' }}
							</NButton>
						</div>
					</div>

					<div>
						<p class="mb-2 flex items-center gap-1.5 text-xs font-semibold tracking-wide text-body-subtle uppercase">
							<Icon size="18"><AlignSpaceAroundHorizontal20Regular /></Icon> Spacing
							<span class="ml-auto font-medium normal-case tabular-nums">{{ densityPercent }}</span>
						</p>
						<div class="flex items-center gap-2">
							<span class="shrink-0 text-[11px] text-body-subtle">Compact</span>
							<input
								type="range"
								:min="MIN_DENSITY"
								:max="MAX_DENSITY"
								step="0.05"
								:value="density"
								class="w-full accent-brand"
								aria-label="Resume spacing"
								title="Resume spacing: tighten to fit on one page, loosen for air (double-click to reset)"
								@input="setDensity(parseFloat(($event.target as HTMLInputElement).value))"
								@dblclick="resetDensity"
							/>
							<span class="shrink-0 text-[11px] text-body-subtle">Roomy</span>
						</div>
					</div>

					<div>
						<p class="mb-2 flex items-center gap-1.5 text-xs font-semibold tracking-wide text-body-subtle uppercase">
							<Icon size="18"><Color16Regular /></Icon> Accent color
						</p>
						<div class="flex flex-wrap items-center gap-2">
							<span
								v-for="c in ACCENTS"
								:key="c"
								class="inline-flex rounded-full ring-2 ring-offset-2 ring-offset-neutral-primary transition"
								:class="
									accent === c
										? 'ring-slate-400 dark:ring-slate-500'
										: 'ring-transparent hover:ring-slate-300 dark:hover:ring-slate-600'
								"
							>
								<NButton circle size="tiny" :color="c" :title="c" @click="accent = c" />
							</span>
						</div>
					</div>

					<div>
						<p class="mb-2 flex items-center gap-1.5 text-xs font-semibold tracking-wide text-body-subtle uppercase">
							<Icon size="18"><TextFont16Regular /></Icon> Font
						</p>
						<div class="grid gap-1.5">
							<NButton
								v-for="f in FONTS"
								:key="f.id"
								block
								size="small"
								icon-placement="right"
								:secondary="font === f.id"
								:style="{ ...fontRowStyle, fontFamily: fontStack(f.id) }"
								@click="selectPreset(f.id)"
							>
								<span class="min-w-0 text-left">
									<span class="block text-[13px] font-medium text-heading">{{ f.name }}</span>
									<span class="block text-[11px] text-body-subtle">{{ f.hint }}</span>
								</span>
								<template v-if="font === f.id" #icon>
									<Icon size="14" class="shrink-0 text-heading" aria-hidden="true"><Checkmark16Regular /></Icon>
								</template>
							</NButton>
							<div class="rounded-lg border" :class="customOpen ? 'border-brand-subtle' : 'border-default'">
								<NButton
									block
									size="small"
									icon-placement="right"
									:bordered="false"
									:secondary="customOpen"
									:style="fontRowStyle"
									@click="openCustomFont"
								>
									<span class="min-w-0 text-left">
										<span class="block text-[13px] font-medium text-heading">Custom</span>
										<span class="block text-[11px] text-body-subtle">Any installed font family</span>
									</span>
									<template v-if="isCustomFont(font)" #icon>
										<Icon size="14" class="shrink-0 text-heading" aria-hidden="true"><Checkmark16Regular /></Icon>
									</template>
								</NButton>
								<div v-if="customOpen" class="border-t border-default p-2">
									<NInput
										v-model:value="customFont"
										size="small"
										placeholder="Georgia, serif"
										:input-props="{ 'aria-label': 'Custom font family' }"
										@keyup.enter="applyCustomFont"
										@blur="applyCustomFont"
									/>
									<p v-if="isCustomFont(font)" class="mt-1 flex items-center gap-1 text-[11px] text-heading">
										<Icon size="12"><Checkmark16Regular /></Icon>
										<span class="truncate">Using {{ fontLabel(font) }}</span>
									</p>
								</div>
							</div>
						</div>
					</div>
				</div>
			</NPopover>
			<!-- Sections: order, names, visibility (saved per profile) -->
			<NPopover
				v-model:show="sectionsOpen"
				trigger="click"
				placement="bottom-start"
				:show-arrow="false"
				:width="304"
				:theme-overrides="popoverThemeOverrides"
			>
				<template #trigger>
					<NButton size="small" title="Reorder, rename, show/hide, lay out resume sections">
						<span class="flex items-center gap-2">
							<span class="flex items-center gap-1">
								<Icon size="16"><List16Regular /></Icon>
								Sections
							</span>
							<span class="mx-1 h-4 w-px bg-current opacity-20" aria-hidden="true"></span>
							<span>{{ visibleSectionCount }}/{{ sectionCount }}</span>
						</span>
					</NButton>
				</template>

				<div class="space-y-3">
					<p class="text-xs text-body-subtle">
						Reorder, rename, show/hide — saved on this profile. Empty name uses the template default. The grid button
						lays a section's entries out in a row instead of a column.
					</p>
					<div class="grid gap-1.5">
						<div
							v-for="s in sections"
							:key="s.id"
							class="relative rounded-lg border border-default bg-neutral-primary-medium p-2 transition"
							:class="{ 'opacity-60 saturate-0': s.visible === false, 'opacity-40': dragSectionId === s.id }"
							@dragover="onSectionDragOver($event, s)"
							@drop="onSectionDrop($event, s)"
						>
							<div
								v-if="dropSectionTarget?.id === s.id && dropSectionTarget.position === 'before'"
								class="pointer-events-none absolute inset-x-2 top-0 h-0.5 rounded-full bg-brand"
							/>
							<div
								v-if="dropSectionTarget?.id === s.id && dropSectionTarget.position === 'after'"
								class="pointer-events-none absolute inset-x-2 bottom-0 h-0.5 rounded-full bg-brand"
							/>
							<div class="flex items-center gap-1.5">
								<span
									class="cursor-grab text-body-subtle hover:text-heading active:cursor-grabbing"
									draggable="true"
									title="Drag to reorder"
									aria-hidden="true"
									@dragstart="onSectionDragStart($event, s)"
									@dragend="onSectionDragEnd"
								>
									<Icon size="16"><ReOrderDotsVertical16Regular /></Icon>
								</span>
								<NSwitch
									size="small"
									:value="s.visible !== false"
									:aria-label="s.visible !== false ? 'Hide section' : 'Show section'"
									:title="s.visible !== false ? 'Hide section' : 'Show section'"
									@update:value="(v) => toggleSection(s.id, Boolean(v))"
								/>
								<div class="min-w-0 flex-1">
									<NInput
										size="small"
										:value="s.title"
										:placeholder="isCustomSection(s.id) ? 'Section name' : sectionLabel(s.id)"
										:title="isCustomSection(s.id) ? 'Rename section' : `Rename “${sectionLabel(s.id)}” section`"
										:maxlength="60"
										@update:value="(v) => renameSection(s.id, v)"
									/>
								</div>
								<NButton
									size="small"
									circle
									quaternary
									title="Move up"
									:disabled="sections.findIndex((x) => x.id === s.id) === 0"
									@click="moveSection(s.id, -1)"
								>
									<Icon size="16"><ArrowUp16Regular /></Icon>
								</NButton>
								<NButton
									size="small"
									circle
									quaternary
									title="Move down"
									:disabled="sections.findIndex((x) => x.id === s.id) === sections.length - 1"
									@click="moveSection(s.id, 1)"
								>
									<Icon size="16"><ArrowDown16Regular /></Icon>
								</NButton>
								<NButton
									v-if="s.id !== 'summary'"
									size="small"
									circle
									:quaternary="sectionDirection(s.id) !== 'row'"
									:color="sectionDirection(s.id) === 'row' ? accent : undefined"
									:text-color="sectionDirection(s.id) === 'row' ? '#ffffff' : undefined"
									:title="sectionDirection(s.id) === 'row' ? 'Use column layout' : 'Use row layout'"
									@click="toggleDirection(s.id)"
								>
									<Icon size="16"><AlignSpaceAroundHorizontal20Regular /></Icon>
								</NButton>
								<NButton
									v-if="isCustomSection(s.id)"
									size="small"
									circle
									quaternary
									type="error"
									title="Delete section everywhere (master + all profiles)"
									@click="emit('delete-section', s.id)"
								>
									<Icon size="16"><Dismiss16Regular /></Icon>
								</NButton>
							</div>
						</div>
					</div>
					<div class="flex gap-2">
						<div class="flex-1">
							<NButton size="small" secondary block @click="resetSections">
								<span class="flex items-center gap-1">
									<Icon size="16"><ArrowReset20Regular /></Icon>
									Reset
								</span>
							</NButton>
						</div>
						<div class="flex-1">
							<NButton size="small" secondary block @click="emit('add-section')">
								<span class="flex items-center gap-1">
									<Icon size="16"><Add16Regular /></Icon>
									Add
								</span>
							</NButton>
						</div>
					</div>
				</div>
			</NPopover>
			<!-- Zoom: out / percent / in -->
			<div class="ml-auto flex shrink-0 items-center gap-1 text-xs text-body-subtle">
				<NButton
					size="small"
					circle
					quaternary
					title="Zoom out"
					aria-label="Zoom out"
					:disabled="zoom <= MIN_ZOOM"
					@click="zoomOut"
				>
					<Icon size="16"><ZoomOut16Regular /></Icon>
				</NButton>
				<NButton size="small" quaternary class="min-w-14" title="Reset zoom to 100%" @click="resetZoom">
					<span class="tabular-nums">{{ zoomPercent }}</span>
				</NButton>
				<NButton
					size="small"
					circle
					quaternary
					title="Zoom in"
					aria-label="Zoom in"
					:disabled="zoom >= MAX_ZOOM"
					@click="zoomIn"
				>
					<Icon size="16"><ZoomIn16Regular /></Icon>
				</NButton>
			</div>
		</div>
		<div
			id="print-area"
			ref="printArea"
			@scroll.passive="onPanelScroll"
			class="shadow-md dark:shadow-lg dark:shadow-black/60 print-area block overflow-auto rounded-lg border border-default bg-neutral-tertiary/70 p-6 select-none lg:min-h-0 lg:flex-1"
			:class="dragging ? 'cursor-grabbing' : 'cursor-grab'"
			@mousedown="onViewportMouseDown"
			@dragstart.prevent
		>
			<div
				class="resume-page overflow-hidden rounded-sm ring-1 ring-slate-900/10"
				:class="{ 'paper-letter': paperSize === 'letter' }"
				:style="{ zoom: printZoom, '--sp': density }"
			>
				<component
					:is="activeComponent"
					:resume="resume"
					:accent="accent"
					:font="font"
					:columns="columns"
					:sections="sections"
				/>
			</div>
		</div>
	</div>
</template>
