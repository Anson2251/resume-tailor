<script setup lang="ts">
import { computed, ref } from 'vue'
import { Icon } from '@vicons/utils'
import { NButton, NSwitch } from 'naive-ui'
import {
	Add16Regular,
	ArrowDown16Regular,
	ArrowUndo16Regular,
	ArrowUp16Regular,
	ArrowUpload16Regular,
	Dismiss16Regular,
	ReOrderDotsVertical16Regular,
} from '../data/icons'
import type { ContentItem, OverridePatch } from '../data/types'

const props = withDefaults(
	defineProps<{
		title: string
		sectionId?: string
		items: ContentItem[]
		canRemove?: boolean
		addLabel?: string
		/** Per-item field overrides for the active profile, and their display labels. */
		overrides?: Record<string, OverridePatch>
		fieldLabels?: Record<string, string>
	}>(),
	{
		sectionId: '',
		canRemove: false,
		addLabel: 'Add item',
		overrides: () => ({}),
		fieldLabels: () => ({}),
	},
)

interface Row {
	item: ContentItem
	visible: boolean
	orderIndex: number
}

/** Ordered ids of the items shown on the active profile (`profile.view[key]`). */
const order = defineModel<string[]>('order', { required: true })
const emit = defineEmits<{
	add: []
	remove: [id: string]
	reset: [id: string]
	apply: [id: string]
}>()

// Slot items stay untyped: each section renders different fields off the same
// slots, so consumers narrow them locally.
defineSlots<{
	heading?: (props: { item: any; index: number; visible: boolean }) => any
	fields?: (props: { item: any }) => any
}>()

// Shown items first, in profile order; then the ones hidden from this profile.
const rows = computed<Row[]>(() => {
	const byId = new Map(props.items.map((item) => [item.id, item]))
	const seen = new Set<string>()
	const shown: Row[] = []
	const hidden: Row[] = []
	for (const id of order.value) {
		const item = byId.get(id)
		if (!item || seen.has(id)) continue
		seen.add(id)
		shown.push({ item, visible: true, orderIndex: order.value.indexOf(id) })
	}
	for (const item of props.items) {
		if (!seen.has(item.id)) hidden.push({ item, visible: false, orderIndex: -1 })
	}
	return [...shown, ...hidden]
})

const shownCount = computed(() => rows.value.filter((row) => row.visible).length)

const hasOverride = (id: string): boolean => Boolean(props.overrides?.[id])
const overrideLabels = (id: string): string[] =>
	Object.keys(props.overrides?.[id] || {}).map((field) => props.fieldLabels?.[field] || field)

function toggle(id: string, visible: boolean): void {
	const next = [...order.value]
	const i = next.indexOf(id)
	if (visible && i === -1) next.push(id)
	else if (!visible && i !== -1) next.splice(i, 1)
	order.value = next
}

function move(id: string, delta: number): void {
	const next = [...order.value]
	const i = next.indexOf(id)
	const target = i + delta
	if (i === -1 || target < 0 || target >= next.length) return
	const [item] = next.splice(i, 1)
	next.splice(target, 0, item)
	order.value = next
}

// --- Drag to reorder (shown items only) ---

const dragId = ref<string | null>(null)
const dropTarget = ref<{ id: string; position: 'before' | 'after' } | null>(null)

function onDragStart(event: DragEvent, row: Row): void {
	if (!row.visible) {
		event.preventDefault()
		return
	}
	const dt = event.dataTransfer
	if (!dt) return
	dragId.value = row.item.id
	dropTarget.value = null
	dt.effectAllowed = 'move'
	dt.setData('text/plain', row.item.id) // required by Firefox
	try {
		const card = (event.currentTarget as HTMLElement | null)?.closest('article')
		if (card) dt.setDragImage(card, 16, 16)
	} catch {
		/* setDragImage can throw before the image is ready — fall back to default */
	}
}

function onDragOver(event: DragEvent, row: Row): void {
	if (!dragId.value || !row.visible || row.item.id === dragId.value) return
	event.preventDefault()
	const dt = event.dataTransfer
	const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect()
	if (!dt || !rect) return
	dt.dropEffect = 'move'
	dropTarget.value = {
		id: row.item.id,
		position: event.clientY < rect.top + rect.height / 2 ? 'before' : 'after',
	}
}

function onDrop(event: DragEvent, row: Row): void {
	if (!dragId.value) return
	event.preventDefault()
	const target = dropTarget.value
	if (target && target.id === row.item.id) {
		const next = [...order.value]
		const from = next.indexOf(dragId.value)
		if (from !== -1) {
			next.splice(from, 1)
			let to = next.indexOf(row.item.id)
			if (to !== -1) {
				if (target.position === 'after') to += 1
				next.splice(to, 0, dragId.value)
				order.value = next
			}
		}
	}
	onDragEnd()
}

function onDragEnd(): void {
	dragId.value = null
	dropTarget.value = null
}
</script>

<template>
	<section
		class="scroll-mt-[150px] rounded-xl border border-default bg-neutral-primary-medium p-5 shadow-md dark:shadow-lg dark:shadow-black/60"
		:id="sectionId || undefined"
	>
		<div class="flex items-baseline justify-between gap-3">
			<h2 class="text-sm font-bold tracking-widest text-body-subtle uppercase">{{ title }}</h2>
			<span class="shrink-0 text-xs text-body-subtle">{{ shownCount }}/{{ items.length }} shown</span>
		</div>

		<div class="mt-4 space-y-3">
			<article
				v-for="(row, i) in rows"
				:key="row.item.id"
				:id="`form-item-${row.item.id}`"
				class="relative scroll-mt-[150px] rounded-lg border bg-neutral-secondary/60 p-4 transition"
				:class="{
					'border-amber-300 dark:border-amber-700': hasOverride(row.item.id),
					'border-default': !hasOverride(row.item.id),
					'opacity-60 saturate-0': !row.visible,
					'opacity-40': dragId === row.item.id,
				}"
				@dragover="onDragOver($event, row)"
				@drop="onDrop($event, row)"
			>
				<!-- Drop indicators -->
				<div
					v-if="dropTarget?.id === row.item.id && dropTarget.position === 'before'"
					class="pointer-events-none absolute inset-x-2 -top-1 h-0.5 rounded-full bg-brand"
				/>
				<div
					v-if="dropTarget?.id === row.item.id && dropTarget.position === 'after'"
					class="pointer-events-none absolute inset-x-2 -bottom-1 h-0.5 rounded-full bg-brand"
				/>

				<div class="mb-3">
					<div class="flex items-start justify-between gap-2">
						<div class="flex min-w-0 items-center gap-1">
							<span
								class="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-md transition"
								:class="
									row.visible
										? 'cursor-grab text-body-subtle hover:text-heading active:cursor-grabbing'
										: 'cursor-not-allowed opacity-30'
								"
								:draggable="row.visible"
								:title="row.visible ? 'Drag to reorder' : 'Hidden on this profile — cannot reorder'"
								aria-hidden="true"
								@dragstart="onDragStart($event, row)"
								@dragend="onDragEnd"
							>
								<Icon size="16"><ReOrderDotsVertical16Regular /></Icon>
							</span>
							<p
								class="min-w-0 text-sm font-semibold"
								:class="row.visible ? 'text-heading' : 'text-body-subtle line-through decoration-black decoration-2'"
							>
								<slot name="heading" :item="row.item" :index="i" :visible="row.visible" />
							</p>
						</div>

						<div class="flex shrink-0 items-center gap-1">
							<NSwitch
								:value="row.visible"
								size="small"
								:aria-label="row.visible ? 'Hide on this profile' : 'Show on this profile'"
								:title="row.visible ? 'Hide on this profile' : 'Show on this profile'"
								@update:value="(v) => toggle(row.item.id, v)"
							/>
							<button
								class="inline-flex h-7 w-7 items-center justify-center rounded-md text-body-subtle transition hover:bg-neutral-tertiary hover:text-heading disabled:opacity-30 disabled:hover:bg-transparent"
								title="Move up"
								:disabled="!row.visible || row.orderIndex === 0"
								@click="move(row.item.id, -1)"
							>
								<Icon size="16"><ArrowUp16Regular /></Icon>
							</button>
							<button
								class="inline-flex h-7 w-7 items-center justify-center rounded-md text-body-subtle transition hover:bg-neutral-tertiary hover:text-heading disabled:opacity-30 disabled:hover:bg-transparent"
								title="Move down"
								:disabled="!row.visible || row.orderIndex === order.length - 1"
								@click="move(row.item.id, 1)"
							>
								<Icon size="16"><ArrowDown16Regular /></Icon>
							</button>
							<button
								class="inline-flex h-7 w-7 items-center justify-center rounded-md text-body-subtle transition hover:bg-danger-soft hover:text-danger disabled:opacity-30 disabled:hover:bg-transparent"
								title="Remove everywhere (master + all profiles)"
								:disabled="!canRemove"
								@click="emit('remove', row.item.id)"
							>
								<Icon size="16"><Dismiss16Regular /></Icon>
							</button>
						</div>
					</div>

					<p
						v-if="hasOverride(row.item.id)"
						class="mt-1 flex flex-wrap items-center gap-x-1.5 text-[11px] leading-relaxed text-amber-600 dark:text-amber-400"
					>
						<span class="min-w-0">Customized for this profile: {{ overrideLabels(row.item.id).join(', ') }}</span>
						<button
							class="inline-flex items-center gap-0.5 font-medium underline hover:text-amber-800 dark:hover:text-amber-200"
							@click="emit('reset', row.item.id)"
						>
							<Icon size="13"><ArrowUndo16Regular /></Icon> Use master
						</button>
						<button
							class="inline-flex items-center gap-0.5 font-medium underline hover:text-amber-800 dark:hover:text-amber-200"
							@click="emit('apply', row.item.id)"
						>
							<Icon size="13"><ArrowUpload16Regular /></Icon> Apply to master
						</button>
					</p>
				</div>

				<slot name="fields" :item="row.item" />
			</article>
		</div>

		<NButton block secondary dashed class="mt-4" @click="emit('add')">
			<template #icon>
				<Icon size="16"><Add16Regular /></Icon>
			</template>
			{{ addLabel }}
		</NButton>
	</section>
</template>
