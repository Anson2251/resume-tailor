import { describe, expect, it } from 'vitest'
import type { Job, MasterResume, PreviewResume } from './types'
import { blankJob, buildPreview } from './workspace'
import { serializeResumeSnapshot, serializeResumeText, walkPreview } from './serialize'

/** Rich, id-stable fixture: 3 experience, 2 projects, 2 education, 3 skills, 1 custom section. */
function fixture(): { master: MasterResume; job: Job } {
	const master: MasterResume = {
		contact: {
			fullName: 'Jordan Lee',
			email: 'jordan.lee@example.com',
			phone: '+1 519 555 0142',
			location: 'Waterloo, ON',
			website: 'jordanlee.dev',
			linkedin: 'linkedin.com/in/jordan-lee',
		},
		experience: [
			{
				id: 'exp-1',
				role: 'Senior Frontend Engineer',
				company: 'Acme Corp',
				location: 'Toronto, ON',
				startDate: 'Jan 2022',
				endDate: '',
				current: true,
				bullets: '- Led the Vue 3 migration, cutting load time by **45%**\n- Built a component library used by 4 teams',
			},
			{
				id: 'exp-2',
				role: 'Frontend Developer',
				company: 'Bright Studio',
				location: 'Remote',
				startDate: 'Jun 2020',
				endDate: 'Dec 2021',
				current: false,
				bullets: '- Shipped the checkout flow for 200k monthly visitors',
			},
			{
				id: 'exp-3',
				role: 'Junior Developer',
				company: 'Cedar Labs',
				location: 'Kitchener, ON',
				startDate: 'May 2019',
				endDate: 'May 2020',
				current: false,
				bullets: '- Maintained the internal admin dashboard',
			},
		],
		projects: [
			{
				id: 'proj-1',
				name: 'Portfolio Site',
				link: 'jordanlee.dev',
				tech: 'Vue 3, Tailwind CSS, Vite',
				startDate: '2023',
				endDate: '',
				bullets: '- Designed and built a personal portfolio with dark mode',
			},
			{
				id: 'proj-2',
				name: 'Budget Tracker',
				link: '',
				tech: 'TypeScript, SQLite',
				startDate: '2022',
				endDate: '2023',
				bullets: '- Offline-first expense tracker with CSV import',
			},
		],
		education: [
			{
				id: 'edu-1',
				school: 'State University',
				degree: 'B.S.',
				field: 'Computer Science',
				startDate: '2016',
				endDate: '2020',
				gpa: '3.8',
				details: 'Relevant coursework: **Data Structures**, HCI',
			},
			{
				id: 'edu-2',
				school: 'Coursera',
				degree: 'Certificate',
				field: 'Cloud Architecture',
				startDate: '2021',
				endDate: '2021',
				gpa: '',
				details: '',
			},
		],
		skills: [
			{ id: 'skill-1', category: 'Languages', items: 'TypeScript, JavaScript, HTML, CSS' },
			{ id: 'skill-2', category: 'Frameworks', items: 'Vue 3, React, Tailwind CSS' },
			{ id: 'skill-3', category: 'Tools', items: 'Git, Vite, Playwright' },
		],
		customSections: [
			{
				id: 'custom-1',
				title: 'Volunteering',
				items: [
					{
						id: 'vol-1',
						heading: 'Community Mentor',
						sub: 'Tech Pathways',
						dates: '2021 – 2023',
						body: '- Mentored 8 students through their first web project',
					},
					{
						id: 'vol-2',
						heading: 'Hackathon Judge',
						sub: 'Local Devfest',
						dates: '2022',
						body: 'Reviewed 12 student projects',
					},
				],
			},
		],
		notes: [],
	}
	const job = blankJob('Acme — Senior Frontend Engineer', master, {
		company: 'Acme Corp',
		jobTitleTarget: 'Senior Frontend Engineer',
		title: 'Senior Frontend Engineer',
		summary: 'Frontend engineer with 6 years of experience building accessible, fast web apps.',
	})
	// One overridden item (role + bullets) exercises the overrides count and
	// the preview overlay.
	job.overrides = {
		'exp-1': { role: 'Staff Frontend Engineer', bullets: '- Led the Vue 3 migration, cutting load time by **45%**' },
	}
	return { master, job }
}

/** 14 experience items force the snapshot's 12-item cap and `… +N more` line. */
function cappedFixture(): { master: MasterResume; job: Job } {
	const master: MasterResume = {
		contact: {
			fullName: 'Casey Nguyen',
			email: 'casey@example.com',
			phone: '',
			location: 'Ottawa, ON',
			website: '',
			linkedin: '',
		},
		experience: Array.from({ length: 14 }, (_, i) => ({
			id: `exp-${i + 1}`,
			role: `Role ${i + 1}`,
			company: `Company ${i + 1}`,
			location: '',
			startDate: '2020',
			endDate: '2021',
			current: false,
			bullets: '',
		})),
		projects: [],
		education: [],
		skills: [],
		customSections: [],
		notes: [],
	}
	const job = blankJob('Capped', master, { company: 'Acme' })
	return { master, job }
}

function emptyPreview(): PreviewResume {
	return {
		contact: {
			fullName: '',
			email: '',
			phone: '',
			location: '',
			website: '',
			linkedin: '',
			title: '',
			summary: '',
		},
		experience: [],
		projects: [],
		education: [],
		skills: [],
		customSections: [],
	}
}

/**
 * Captured from `resumeSnapshot` BEFORE the F4 refactor (1695 UTF-8 bytes).
 * This literal is the byte-equality contract for the structured snapshot.
 */
const GOLDEN_SNAPSHOT = `Target title: Senior Frontend Engineer
Target: Acme Corp — Senior Frontend Engineer
Summary: Frontend engineer with 6 years of experience building accessible, fast web apps.
Experience (3 shown):
  - id=exp-1 role=Staff Frontend Engineer | company=Acme Corp | startDate=Jan 2022 | bullets=- Led the Vue 3 migration, cutting load time by **45%**
  - id=exp-2 role=Frontend Developer | company=Bright Studio | startDate=Jun 2020 | endDate=Dec 2021 | bullets=- Shipped the checkout flow for 200k monthly visitors
  - id=exp-3 role=Junior Developer | company=Cedar Labs | startDate=May 2019 | endDate=May 2020 | bullets=- Maintained the internal admin dashboard
Projects (2 shown):
  - id=proj-1 name=Portfolio Site | tech=Vue 3, Tailwind CSS, Vite | bullets=- Designed and built a personal portfolio with dark mode
  - id=proj-2 name=Budget Tracker | tech=TypeScript, SQLite | bullets=- Offline-first expense tracker with CSV import
Education (2 shown):
  - id=edu-1 school=State University | degree=B.S. | field=Computer Science | details=Relevant coursework: **Data Structures**, HCI
  - id=edu-2 school=Coursera | degree=Certificate | field=Cloud Architecture
Skills (3 shown):
  - id=skill-1 category=Languages | items=TypeScript, JavaScript, HTML, CSS
  - id=skill-2 category=Frameworks | items=Vue 3, React, Tailwind CSS
  - id=skill-3 category=Tools | items=Git, Vite, Playwright
Custom/Volunteering (2 shown):
  - id=vol-1 heading=Community Mentor | sub=Tech Pathways | dates=2021 – 2023 | body=- Mentored 8 students through their first web project
  - id=vol-2 heading=Hackathon Judge | sub=Local Devfest | dates=2022 | body=Reviewed 12 student projects
Overrides: 1 customized item(s)`

/** Captured from `resumeSnapshot` BEFORE the F4 refactor (1155 UTF-8 bytes). */
const GOLDEN_CAPPED_SNAPSHOT = `Target title: (none)
Target: Acme
Summary: (none)
Experience (14 shown):
  - id=exp-1 role=Role 1 | company=Company 1 | startDate=2020 | endDate=2021
  - id=exp-2 role=Role 2 | company=Company 2 | startDate=2020 | endDate=2021
  - id=exp-3 role=Role 3 | company=Company 3 | startDate=2020 | endDate=2021
  - id=exp-4 role=Role 4 | company=Company 4 | startDate=2020 | endDate=2021
  - id=exp-5 role=Role 5 | company=Company 5 | startDate=2020 | endDate=2021
  - id=exp-6 role=Role 6 | company=Company 6 | startDate=2020 | endDate=2021
  - id=exp-7 role=Role 7 | company=Company 7 | startDate=2020 | endDate=2021
  - id=exp-8 role=Role 8 | company=Company 8 | startDate=2020 | endDate=2021
  - id=exp-9 role=Role 9 | company=Company 9 | startDate=2020 | endDate=2021
  - id=exp-10 role=Role 10 | company=Company 10 | startDate=2020 | endDate=2021
  - id=exp-11 role=Role 11 | company=Company 11 | startDate=2020 | endDate=2021
  - id=exp-12 role=Role 12 | company=Company 12 | startDate=2020 | endDate=2021
  … +2 more
Projects (0 shown):
  (none shown)
Education (0 shown):
  (none shown)
Skills (0 shown):
  (none shown)
Overrides: 0 customized item(s)`

const GOLDEN_TEXT = `Jordan Lee
Senior Frontend Engineer
jordan.lee@example.com | +1 519 555 0142 | Waterloo, ON | jordanlee.dev | linkedin.com/in/jordan-lee

SUMMARY
Frontend engineer with 6 years of experience building accessible, fast web apps.

EXPERIENCE
Staff Frontend Engineer — Acme Corp — Toronto, ON (Jan 2022 – Present)
- Led the Vue 3 migration, cutting load time by 45%

Frontend Developer — Bright Studio — Remote (Jun 2020 – Dec 2021)
- Shipped the checkout flow for 200k monthly visitors

Junior Developer — Cedar Labs — Kitchener, ON (May 2019 – May 2020)
- Maintained the internal admin dashboard

PROJECTS
Portfolio Site — Vue 3, Tailwind CSS, Vite (2023)
jordanlee.dev
- Designed and built a personal portfolio with dark mode

Budget Tracker — TypeScript, SQLite (2022 – 2023)
- Offline-first expense tracker with CSV import

EDUCATION
B.S. Computer Science — State University (2016 – 2020) GPA 3.8
Relevant coursework: Data Structures, HCI

Certificate Cloud Architecture — Coursera (2021)

SKILLS
Languages: TypeScript, JavaScript, HTML, CSS
Frameworks: Vue 3, React, Tailwind CSS
Tools: Git, Vite, Playwright

VOLUNTEERING
Community Mentor — Tech Pathways (2021 – 2023)
- Mentored 8 students through their first web project

Hackathon Judge — Local Devfest (2022)
Reviewed 12 student projects`

const utf8Bytes = (text: string): number => new TextEncoder().encode(text).length

describe('walkPreview', () => {
	it('walks sections in resume order and appends custom sections', () => {
		const { master, job } = fixture()
		const sections = walkPreview(buildPreview(master, job))
		expect(sections.map((section) => section.kind)).toEqual(['experience', 'projects', 'education', 'skills', 'custom'])
		expect(sections.map((section) => section.title)).toEqual([
			'Experience',
			'Projects',
			'Education',
			'Skills',
			'Volunteering',
		])
		expect(sections[0].items.map((item) => item.id)).toEqual(['exp-1', 'exp-2', 'exp-3'])
		expect(sections[4].items.map((item) => item.id)).toEqual(['vol-1', 'vol-2'])
	})

	it('includes empty built-in sections and every custom section', () => {
		const preview = emptyPreview()
		preview.customSections = [
			{ id: 'c1', title: 'Awards', items: [] },
			{ id: 'c2', title: 'Publications', items: [] },
		]
		const sections = walkPreview(preview)
		expect(sections.map((section) => section.title)).toEqual([
			'Experience',
			'Projects',
			'Education',
			'Skills',
			'Awards',
			'Publications',
		])
		expect(sections.every((section) => section.items.length === 0)).toBe(true)
	})
})

describe('serializeResumeSnapshot (golden, byte-identical to pre-refactor output)', () => {
	it('pins the representative fixture snapshot', () => {
		const { master, job } = fixture()
		const output = serializeResumeSnapshot(job, buildPreview(master, job))
		expect(output).toBe(GOLDEN_SNAPSHOT)
		expect(utf8Bytes(output)).toBe(1695)
		expect(output.length).toBe(1691)
	})

	it('pins the 12-item cap and `… +N more` line', () => {
		const { master, job } = cappedFixture()
		const output = serializeResumeSnapshot(job, buildPreview(master, job))
		expect(output).toBe(GOLDEN_CAPPED_SNAPSHOT)
		expect(utf8Bytes(output)).toBe(1155)
		expect(output).toContain('  … +2 more')
		expect(output).toContain('  - id=exp-12 ')
		expect(output).not.toContain('  - id=exp-13 ')
	})

	it('renders the unavailable fallback without losing the header or override count', () => {
		const { job } = fixture()
		const output = serializeResumeSnapshot(job, null)
		expect(output).toBe(
			[
				'Target title: Senior Frontend Engineer',
				'Target: Acme Corp — Senior Frontend Engineer',
				'Summary: Frontend engineer with 6 years of experience building accessible, fast web apps.',
				'(resume snapshot unavailable)',
				'Overrides: 1 customized item(s)',
			].join('\n'),
		)
	})
})

describe('serializeResumeText', () => {
	it('pins the plain-text rendering of the representative fixture', () => {
		const { master, job } = fixture()
		const output = serializeResumeText(buildPreview(master, job))
		expect(output).toBe(GOLDEN_TEXT)
		expect(utf8Bytes(output)).toBe(1330)
	})

	it('opens with the contact block and skips empty contact fields', () => {
		const { master, job } = fixture()
		const output = serializeResumeText(buildPreview(master, job))
		const header = output.split('\n\n')[0].split('\n')
		expect(header).toEqual([
			'Jordan Lee',
			'Senior Frontend Engineer',
			'jordan.lee@example.com | +1 519 555 0142 | Waterloo, ON | jordanlee.dev | linkedin.com/in/jordan-lee',
		])
		expect(header[2]).not.toContain(' |  | ')
	})

	it('renders section headings in resume order', () => {
		const { master, job } = fixture()
		const output = serializeResumeText(buildPreview(master, job))
		const headings = ['EXPERIENCE', 'PROJECTS', 'EDUCATION', 'SKILLS', 'VOLUNTEERING']
		const positions = headings.map((heading) => output.indexOf(`\n${heading}\n`))
		expect(positions.every((position) => position >= 0)).toBe(true)
		expect([...positions].sort((a, b) => a - b)).toEqual(positions)
	})

	it('renders dates, including Present and single-year ranges', () => {
		const { master, job } = fixture()
		const output = serializeResumeText(buildPreview(master, job))
		expect(output).toContain('(Jan 2022 – Present)')
		expect(output).toContain('(Jun 2020 – Dec 2021)')
		expect(output).toContain('Portfolio Site — Vue 3, Tailwind CSS, Vite (2023)')
		expect(output).toContain('Certificate Cloud Architecture — Coursera (2021)')
		expect(output).not.toContain('(2021 – 2021)')
	})

	it('normalizes bullets and strips markdown emphasis', () => {
		const preview = emptyPreview()
		preview.experience = [
			{
				id: 'e1',
				role: 'Engineer',
				company: 'Acme',
				location: '',
				startDate: '2020',
				endDate: '2021',
				current: false,
				bullets: 'first point\n* second point\n3. third **bold** point',
			},
		]
		const output = serializeResumeText(preview)
		expect(output).toContain(
			['EXPERIENCE', 'Engineer — Acme (2020 – 2021)', '- first point', '- second point', '- third bold point'].join(
				'\n',
			),
		)
		expect(output).not.toContain('**')
		expect(output.split('\n').filter((line) => line.startsWith('- '))).toHaveLength(3)
	})

	it('renders skill groups as `Category: skills`', () => {
		const { master, job } = fixture()
		const output = serializeResumeText(buildPreview(master, job))
		expect(output).toContain('Languages: TypeScript, JavaScript, HTML, CSS')
		expect(output).toContain('Frameworks: Vue 3, React, Tailwind CSS')
		expect(output).toContain('Tools: Git, Vite, Playwright')
	})

	it('renders custom sections under their own heading', () => {
		const { master, job } = fixture()
		const output = serializeResumeText(buildPreview(master, job))
		expect(output).toContain(
			[
				'VOLUNTEERING',
				'Community Mentor — Tech Pathways (2021 – 2023)',
				'- Mentored 8 students through their first web project',
				'',
				'Hackathon Judge — Local Devfest (2022)',
				'Reviewed 12 student projects',
			].join('\n'),
		)
	})

	it('omits empty and blank sections, and returns no text for an empty resume', () => {
		const preview = emptyPreview()
		preview.contact.fullName = 'Jordan Lee'
		preview.experience = [
			{
				id: 'e1',
				role: '',
				company: '',
				location: '',
				startDate: '',
				endDate: '',
				current: false,
				bullets: '',
			},
		]
		preview.customSections = [{ id: 'c1', title: 'Awards', items: [] }]
		const output = serializeResumeText(preview)
		expect(output).toBe('Jordan Lee')
		expect(output).not.toContain('EXPERIENCE')
		expect(output).not.toContain('AWARDS')
		expect(serializeResumeText(emptyPreview())).toBe('')
	})

	it('renders the summary only when present', () => {
		const { master, job } = fixture()
		const output = serializeResumeText(buildPreview(master, job))
		expect(output).toContain(
			'SUMMARY\nFrontend engineer with 6 years of experience building accessible, fast web apps.',
		)

		const preview = emptyPreview()
		preview.contact.fullName = 'Jordan Lee'
		expect(serializeResumeText(preview)).not.toContain('SUMMARY')
	})
})
