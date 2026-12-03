import { beforeEach, describe, expect, it } from 'vitest'
import {
	EMPTY_SCROLL,
	MAX_DRAFTS,
	agentKey,
	clearAgentDraft,
	clearPanelUi,
	getAgentDraft,
	getScroll,
	scrollKey,
	setAgentDraft,
	setScroll,
} from './panelUi'

describe('panel UI state', () => {
	beforeEach(() => {
		clearPanelUi()
	})

	it('keys chat state by pane and conversation, so both panes stay isolated', () => {
		expect(agentKey('a', 'conv-1')).toBe('agent:a:conv-1')
		expect(agentKey('b', 'conv-1')).toBe('agent:b:conv-1')
		expect(agentKey('a', null)).toBe('agent:a:none')
		expect(agentKey('a', 'conv-1')).not.toBe(agentKey('a', 'conv-2'))
	})

	it('keys scroll surfaces per pane and detail', () => {
		expect(scrollKey('form', 'a')).toBe('form:a')
		expect(scrollKey('preview', 'b', 'resume')).toBe('preview:b:resume')
		expect(scrollKey('jd', 'a', 'job-1')).toBe('jd:a:job-1')
	})

	it('stores drafts and returns an empty string for unknown keys', () => {
		expect(getAgentDraft('agent:a:conv-1')).toBe('')
		setAgentDraft('agent:a:conv-1', 'half-written prompt')
		expect(getAgentDraft('agent:a:conv-1')).toBe('half-written prompt')
		expect(getAgentDraft('agent:b:conv-1')).toBe('')
	})

	it('drops a draft when it is emptied or cleared', () => {
		setAgentDraft('agent:a:conv-1', 'text')
		setAgentDraft('agent:a:conv-1', '')
		expect(getAgentDraft('agent:a:conv-1')).toBe('')
		setAgentDraft('agent:a:conv-1', 'text again')
		clearAgentDraft('agent:a:conv-1')
		expect(getAgentDraft('agent:a:conv-1')).toBe('')
	})

	it('keeps only the most recent drafts', () => {
		for (let i = 0; i < MAX_DRAFTS + 5; i++) setAgentDraft(`agent:a:conv-${i}`, `draft ${i}`)
		expect(getAgentDraft('agent:a:conv-0')).toBe('')
		expect(getAgentDraft(`agent:a:conv-${MAX_DRAFTS + 4}`)).toBe(`draft ${MAX_DRAFTS + 4}`)
		// Editing an existing key refreshes it instead of growing the store.
		setAgentDraft('agent:a:conv-5', 'edited')
		expect(getAgentDraft('agent:a:conv-5')).toBe('edited')
	})

	it('round-trips scroll positions and keeps omitted axes', () => {
		expect(getScroll('form:a')).toBe(EMPTY_SCROLL)
		setScroll('form:a', { top: 120 })
		expect(getScroll('form:a')).toEqual({ top: 120, left: 0 })
		setScroll('form:a', { left: 40 })
		expect(getScroll('form:a')).toEqual({ top: 120, left: 40 })
		setScroll('form:a', { top: 0, left: 0 })
		expect(getScroll('form:a')).toBe(EMPTY_SCROLL)
	})

	it('clamps junk scroll values to non-negative integers', () => {
		setScroll('preview:a:resume', { top: -50, left: Number.NaN })
		expect(getScroll('preview:a:resume')).toBe(EMPTY_SCROLL)
		setScroll('preview:a:resume', { top: 12.6, left: Number.POSITIVE_INFINITY })
		expect(getScroll('preview:a:resume')).toEqual({ top: 13, left: 0 })
	})

	it('keeps panes and surfaces independent', () => {
		setScroll('preview:a:resume', { top: 10 })
		setScroll('preview:b:resume', { top: 20 })
		setScroll('preview:a:letter', { top: 30 })
		expect(getScroll('preview:a:resume').top).toBe(10)
		expect(getScroll('preview:b:resume').top).toBe(20)
		expect(getScroll('preview:a:letter').top).toBe(30)
	})

	it('clears everything', () => {
		setAgentDraft('agent:a:conv-1', 'draft')
		setScroll('form:a', { top: 10 })
		clearPanelUi()
		expect(getAgentDraft('agent:a:conv-1')).toBe('')
		expect(getScroll('form:a')).toBe(EMPTY_SCROLL)
	})
})
