// Single source of truth for facts that appear on more than one page, in the
// sitemap, in llms.txt or in structured data. Change a fact here, never inline.
// Every claim must be true of the build a visitor actually downloads.
import { appWords } from './app-words';
import { LOCALES, TRANSLATED, TRANSLATIONS, englishPath, langOf, localize } from '../i18n/locales';
import { PAGE_META } from '../i18n/pages';
import { t } from '../i18n/ui';

export const SITE = {
  name: 'Zaaheen',
  origin: 'https://zaaheen.com',
  locale: 'en_GB',
  lang: 'en-GB',
  tagline: 'A private memory for your AI assistants',
  summary:
    'Zaaheen keeps what your AI assistants know about you on your own computer, ' +
    'encrypted, and entirely under your control.',
  themeColor: '#faf8f3',
  ogImage: '/og-v3.png',
  // What the link-preview picture says (scripts/og-card.html).
  ogImageAlt: 'Zaaheen: One memory for all your AI apps',
  logo: { path: '/icon-512.png', width: 512, height: 512 },
} as const;

// The company, as its Dubai trade licence names it (founder, 2026-09-25). The
// licence is home-based with no business address, so no street address ever
// appears; the founder's personal phone and email are never published.
export const COMPANY = {
  legalName: 'Zaaheen Artificial Intelligence Developing Services',
  licence: 'Dubai trade licence 1651252',
  city: 'Dubai',
  country: 'AE',
  // General support. Coaching bookings use COACHING.email.
  email: 'customerservice@zaaheen.com',
} as const;

// Our own sign-in and sign-up pages, on their own origin (AUTH-PAGES-DESIGN D1,
// astro.account.config.mjs). The header's "Sign in" / "Get started" link here,
// and public/.htaccess forwards /sign-in and /sign-up here; scripts/audit.mjs
// pins both. Deployed by site.yml's account jobs, switched on by ACCOUNT_PUBLISH;
// zaaheen.com itself is never published before them (site.yml).
export const ACCOUNT = {
  signIn: 'https://account.zaaheen.com/sign-in/',
  page: 'https://account.zaaheen.com/account/',
  signUp: 'https://account.zaaheen.com/sign-up/',
  // s86 (LAUNCH-CHECKLIST H15): every page that names it links it.
  deleteAccount: 'https://account.zaaheen.com/delete-account/',
} as const;

export const RELEASE = {
  // false until the public installer is uploaded and live payments are set up
  // (founder, session 63: the website and coaching go live first). While false,
  // every download button reads "Coming soon for Windows and Mac", no page links to
  // either download, and the deploy leaves /pay out of the published site (site.yml;
  // scripts/audit.mjs treats a home page without the installer link as "not on
  // sale"). Set true in the same change that uploads the installer.
  available: true,
  version: '0.3.11',
  windows: {
    // The name .github/workflows/release-build.yml gives the production installer.
    file: 'Zaaheen_0.3.11_x64.msi',
    url: 'https://dl.zaaheen.com/Zaaheen_0.3.11_x64.msi',
    // As Windows Explorer reports it (158,015,488 bytes, the 0.3.11 production rebuild with the Memories cards, session 139).
    size: '150 MB',
    // SHA-256 of the file on dl.zaaheen.com, published so people can check their
    // download (security audit s89). Every release sets it from the build's
    // .sha256.txt, read back from dl.zaaheen.com; scripts/release-facts.test.mjs.
    sha256: 'f66a6ac87c388fc11cbbd9c86d95d6d9f43fa23f1cdde114900278e9aab9dbb5',
    arch: '64-bit',
    // Only Windows 11 has been tested. Do not claim Windows 10 until it has been.
    tested: 'Windows 11',
  },
  // The Mac launches with Windows (founder, session 78). Apple chip only
  // (founder, session 77). Signed and notarised by Apple, a disk image to drag
  // into Applications.
  mac: {
    file: 'Zaaheen_0.3.11_aarch64.dmg',
    url: 'https://dl.zaaheen.com/Zaaheen_0.3.11_aarch64.dmg',
    // As Finder counts it (157,779,304 bytes, the 0.3.11 production rebuild with the Memories cards, session 139).
    size: '158 MB',
    sha256: '468f8b95fbfa33c1da2faab8f9cce89fa0a8b3a68a84c35ffe57a329020b115b',
    arch: 'Apple chip (M1 or newer)',
    // Only macOS 26 has been tested. Do not claim older versions until they have been.
    tested: 'macOS 26',
  },
} as const;

/** "Windows and Mac": the platforms the app runs on, for running text. */
export const PLATFORMS = 'Windows and Mac';

// Apps we have verified end to end against a real install. Add one only after a
// live test; the site must never promise an app we have not seen work.
// ChatGPT: the desktop app, live-tested in session 59 (CONNECT-APPS-DESIGN.md).
// Antigravity (session 64: memories shared both ways), Codex (session 82:
// connected and recalled) and Claude Code (session 85: read and saved) were
// added in session 90 (founder: "Yes, add all three"), so every app with a
// connect guide is named as tested.
export const VERIFIED_APPS = ['Claude', 'Cursor', 'ChatGPT', 'Claude Code', 'Codex', 'Antigravity'] as const;

// The three apps the home page's pictures draw (the before-and-after cards and
// the animated window): the layouts hold three. Running text names them all.
export const PICTURED_APPS = VERIFIED_APPS.slice(0, 3);

// The home page's animated app window only (founder, session 61: "keep hermes
// and openclaw .. we will test them shortly"). A picture, never a written
// claim: move an app to VERIFIED_APPS after its live test. Claude Code and Codex
// joined in session 106 (founder: "add codex and claude code as well").
export const DEMO_APPS = [...PICTURED_APPS, 'Claude Code', 'Codex', 'Hermes', 'OpenClaw'] as const;

/** "Claude, Cursor and ChatGPT": the verified apps as one English list. */
export const verifiedAppList = (): string =>
  VERIFIED_APPS.length < 2
    ? VERIFIED_APPS.join('')
    : `${VERIFIED_APPS.slice(0, -1).join(', ')} and ${VERIFIED_APPS[VERIFIED_APPS.length - 1]}`;

// The subscription, as the app sells it (SIGNIN-DESIGN.md §8.26, ADR-104).
export const TRIAL = { days: 30, card: false } as const;

// The prices in US dollars (Paddle's catalogue), and the plan buttons' words as
// the app shows them ("$5 a month" / "$48 a year").
export const PRICES = { monthly: 5, yearly: 48, currency: 'USD' } as const;
export const PLANS = {
  monthly: `$${PRICES.monthly} a month`,
  yearly: `$${PRICES.yearly} a year`,
} as const;

// The home page's FAQ, above the footer (founder, session 63: written during the
// SEO setup). Questions people actually search for, the first one defining the
// product (SEO-HANDOFF §3a rule 18); plain HTML, never FAQPage schema. While
// empty, the section is left out of the built site and shows a placeholder only
// in the dev preview, so it never blocks publishing.
// Session 71: questions from the choosing-a-memory-tool research
// (pricing-research-s69 §5) that the Pricing FAQ does not already answer, plus
// how-it-works questions; every answer restates a fact already on /docs/,
// /ai-and-your-data/ or this page. Pricing, trial, cancelling and competitors
// live in the Pricing FAQ (src/data/pricing.ts), so the two never duplicate.
/** A FAQ entry; `link` is shown after the answer (session 90 SEO audit: answers that name a page link to it). */
export type Faq = { q: string; a: string; link?: { href: string; text: string } };

export const FAQ: readonly Faq[] = [
  {
    q: 'What does Zaaheen do?',
    a: `Zaaheen gives your AI apps one shared memory about you. Tell ${verifiedAppList()} something once, and every app you connect can recall it later. It runs on your Windows PC or Mac and keeps your memories there, encrypted.`,
  },
  // Brand questions (founder, session 71: "how is zaaheen better than other
  // memory providers .. why choose zaaheen"). Stated as what Zaaheen does, never
  // as others' faults; the sourced, dated comparison stays on /pricing/.
  {
    q: 'Why choose Zaaheen over other AI memory tools?',
    a: `Zaaheen puts three things together. Your memories stay on your own computer, encrypted, and our servers never receive them. One memory works across all your connected AI apps instead of a separate one inside each. And you stay in charge: see every memory, forget any one, download them all, or delete everything in one step. It costs ${PLANS.monthly} or ${PLANS.yearly} after a ${TRIAL.days}-day free trial with no card. Our Pricing page compares it with other memory tools, checked on each company's own website.`,
    link: { href: '/pricing/#compare', text: 'Compare Zaaheen with other memory tools' },
  },
  {
    q: 'Where does Zaaheen keep my memories?',
    a: 'On your own computer, encrypted, and they are never uploaded. You can move them to another folder or drive from Settings with Move my memories.',
  },
  {
    q: 'Can I see and delete what my AI apps remember about me?',
    a: 'Yes. Every memory is listed in the Zaaheen app, where you can search it or forget any one. Delete everything, under Settings, destroys the encryption key and the memory files in one step.',
  },
  {
    q: 'Do I need an account to use Zaaheen?',
    a: `Yes. You create an account or sign in when you first open the app, and that first sign-in from the app starts your ${TRIAL.days}-day free trial. The account handles sign-in and your subscription. It never holds your memories.`,
  },
  {
    q: 'Do I need to know what MCP is?',
    a: `No. MCP is the standard way AI apps connect to tools, and the Zaaheen app connects ${verifiedAppList()} for you. For other AI apps that support MCP, the Documents page shows how.`,
    link: { href: '/docs/#connecting', text: 'How to connect your AI apps' },
  },
  // Session 90: the questions people search for most, in their own words
  // (keyword research, SEO-HANDOFF §0). Founder-approved ("perfect"). Each
  // states only what the app does today and links the guide that shows it.
  {
    q: 'Does Claude Code remember things between sessions?',
    a: 'Claude Code keeps notes for each project in files such as CLAUDE.md. Connect it to Zaaheen once, with one command, and it can also save what it learns about you and how you work, then recall it in any later session and in every project. Your other connected AI apps share the same memories.',
    // The full answer is the Learn article (s91); it links the connect guide.
    link: { href: '/learn/does-claude-code-remember-between-sessions/', text: 'Does Claude Code remember between sessions?' },
  },
  {
    q: 'Does Cursor remember me between chats?',
    a: 'Yes, once Cursor is connected to Zaaheen. It can save what it learns about you as you work and look it up in any later chat or project. Cursor checks Zaaheen by itself when you ask about yourself.',
    link: { href: '/docs/connect-cursor/', text: 'Connect Cursor' },
  },
  {
    q: 'Can I use one memory across Claude Code, Cursor and Codex?',
    a: 'Yes. Connect each of them to Zaaheen once, and they all read from and save to the same memory on your computer. A preference you tell Claude Code is there when you open Cursor or Codex. The notes Claude Code, Codex and Gemini CLI already keep about you can come in too: in the Zaaheen app, open "Bring memories from another AI" and choose "Your AI coding tools".',
    // The full answer is the Learn article (s91).
    link: { href: '/learn/one-memory-across-claude-code-cursor-and-codex/', text: 'One memory across Claude Code, Cursor and Codex' },
  },
  {
    q: 'How do I switch between ChatGPT and Claude without losing context?',
    a: "Connect both to Zaaheen. What you tell either app goes into one memory on your computer, so the other can recall it after you switch. Each app's own built-in memory can't be imported in one click yet, so ask the app you've been using to save what matters to Zaaheen.",
    // The full answer is the Learn article (s91).
    link: { href: '/learn/share-memory-between-chatgpt-and-claude/', text: 'How to share memory between ChatGPT and Claude' },
  },
  {
    q: 'What is an MCP memory server?',
    a: 'MCP is the standard way AI apps connect to tools. A memory server is a tool that gives AI apps somewhere to save facts about you and look them up later. Zaaheen is one: it runs on your own computer and lets connected apps read, search, save, correct and forget memories.',
    link: { href: '/docs/#connecting', text: 'How to connect your AI apps' },
  },
  {
    q: 'Does ChatGPT work with Zaaheen?',
    a: "Yes, the ChatGPT app for your computer. Add Zaaheen in ChatGPT's Settings, under Plugins, then MCP, and use it in a Work or Codex chat. ChatGPT's Chat mode, and ChatGPT in a web browser, can't connect to apps on your computer.",
    link: { href: '/docs/connect-chatgpt/', text: 'Connect ChatGPT' },
  },
  {
    q: 'Does Zaaheen use AI itself?',
    a: 'Yes, three small AI models that run on your own computer: one understands meaning, one ranks results, and one tidies up. Once downloaded they work offline, and your memories never pass through an online AI service. Zaaheen hands your AI apps the memories that match, as stored, and the app you are using writes the reply.',
  },
  {
    q: 'What does tidying up do?',
    a: 'It merges near-duplicate memories, settles facts that contradict each other in favour of the newer one, and moves memories you never use out of everyday recall. It never deletes a memory. Setup turns it on, every day at 3 am, unless you choose Not now, and you can change or turn it off under Consolidation. What it needs, about 2.5 GB, downloads once during setup.',
  },
  {
    q: 'Who makes Zaaheen?',
    a: `Zaaheen is made by ${COMPANY.legalName}, a company licensed in Dubai. We build software for people who use AI every day, and this private memory for your AI apps is our first product. You can reach us at ${COMPANY.email}.`,
  },
];

export const INDEXNOW_KEY = 'dc7e96914b463f8b38a2ca7309b9a25f';

// The 1-to-1 coaching booking app. It is a separate app (Next.js, with payments)
// on its own sub-address: two site engines cannot share one host without a
// router in front of the whole site (founder decision, 2026-09-12).
export const COACHING = {
  // Open since session 100 (2026-10-19): coaching.zaaheen.com live and a real
  // payment, refund and all six sessions tested. false leaves every booking
  // link out and the buttons read "Booking opens soon" (founder, session 75).
  bookingOpen: true,
  bookingUrl: 'https://coaching.zaaheen.com/training',
  // Manage my booking: with the emailed link it opens the booking; without
  // one it asks for the email address and sends a fresh link (s93).
  manageUrl: 'https://coaching.zaaheen.com/training/book/manage',
  // The online "withdraw from contract" function, which UK and EU law asks to
  // be easy to find on every coaching page (legal report 6.5).
  withdrawUrl: 'https://coaching.zaaheen.com/training/book/withdraw',
  // The Knowledge Centre mailbox: coaching bookings (founder, 2026-09-25).
  email: 'knowledgecentre@zaaheen.com',
} as const;

// The AI Readiness Assessment (consulting for businesses, notes
// ai-assessment/AI-ASSESSMENT-DESIGN.md, ADR-121). Its enquiry form is the
// zaaheen-consulting Worker's own page (workers/consulting), so zaaheen.com's
// policy never has to allow another host; this site only links to it.
export const CONSULTING = {
  enquiryUrl: 'https://consulting.zaaheen.com/',
  // A shared mailbox in our Microsoft 365 tenant (design §5).
  email: 'consulting@zaaheen.com',
} as const;

// The top bar on every page. Labels and order are the founder's (Pricing added
// session 67).
export const NAV = [
  { href: '/products/', label: 'Products' },
  { href: '/knowledge-centre/', label: 'Knowledge Centre' },
  // The AI Readiness Assessment, after Knowledge Centre (founder s129:
  // "products, knowledge centre, (this new tab), documents, learn, pricing").
  { href: '/consulting/', label: 'AI Assessment' },
  { href: '/docs/', label: 'Documents' },
  // Learn (s91 plan); after Knowledge Centre since s94, now after Documents
  // (founder s129 order above).
  { href: '/learn/', label: 'Learn' },
  { href: '/pricing/', label: 'Pricing' },
] as const;

export interface PageEntry {
  /** Canonical path with trailing slash, e.g. '/privacy/'. */
  path: string;
  title: string;
  description: string;
  /**
   * Files (relative to site/) whose content makes up this page, its own page
   * file first: a guide's datePublished is the commit that added that file
   * (lib/lastmod.ts). Its last-updated date is not taken from these but from
   * its own words (scripts/page-dates.mjs).
   */
  sources: string[];
  /**
   * The page's short name in a breadcrumb trail, e.g. 'Knowledge Centre'.
   * Needed by every nested page and every parent of one (breadcrumbsFor).
   */
  crumb?: string;
  /**
   * The page this one sits under in the breadcrumb trail when that is not what
   * its address says: the policies live at /terms/ etc. but are reached through
   * the Documents menu, so their trail is Home › Documents › the page.
   */
  parent?: string;
  /**
   * A how-to guide under /docs/ (layouts/Guide.astro): its H1, which is also
   * the headline of its Article JSON-LD (lib/seo.ts; scripts/audit.mjs
   * requires the two to be identical).
   */
  heading?: string;
  /**
   * A contact page: its WebPage is a ContactPage and it carries no Article
   * (SEO audit, session 90: a contact form is not an article).
   */
  contact?: true;
}

export const PAGES: PageEntry[] = [
  {
    path: '/',
    title: 'Zaaheen: one private memory for Claude, ChatGPT and Cursor',
    description:
      'Zaaheen gives Claude, Cursor, ChatGPT and other AI apps one shared memory about you, encrypted on your own computer. For Windows and Mac, 30 days free.',
    sources: ['src/pages/index.astro', 'src/data/site.ts'],
  },
  {
    path: '/products/',
    title: 'Products: a private memory for your AI apps · Zaaheen',
    description:
      'The products Zaaheen makes, starting with a private, encrypted memory that your AI assistants share on your own computer.',
    sources: ['src/pages/products.astro', 'src/data/site.ts'],
  },
  {
    path: '/docs/',
    crumb: 'Documents',
    title: 'Help and guides for the memory app · Zaaheen',
    description:
      'Guides for Zaaheen products: connecting Claude, Cursor and other AI apps, keeping your data safe, and fixing common problems.',
    sources: ['src/pages/docs.astro', 'src/data/site.ts'],
  },
  {
    path: '/knowledge-centre/',
    crumb: 'Knowledge Centre',
    title: 'Knowledge Centre: AI coaching sessions · Zaaheen',
    description:
      'Learn to work with AI properly: private 1-to-1 AI coaching sessions from Zaaheen, built around a real task and booked online.',
    sources: ['src/pages/knowledge-centre/index.astro', 'src/data/site.ts'],
  },
  {
    path: '/consulting/',
    crumb: 'AI Readiness Assessment',
    title: 'AI Readiness Assessment for businesses · Zaaheen',
    description:
      'An independent AI readiness assessment, on site and department by department, by someone who has run operations. We sell no tools and take no commissions.',
    sources: ['src/pages/consulting.astro', 'src/data/consulting.ts', 'src/data/site.ts'],
  },
  // The consulting documents (founder s129: written after research, notes
  // ai-assessment/RESEARCH-CONSULTING-{TERMS,PRIVACY,REFUNDS}-S129.md).
  {
    path: '/consulting/terms/',
    crumb: 'Terms of Service',
    title: 'Terms of Service · Zaaheen AI Readiness Assessment',
    description:
      'The terms for an AI Readiness Assessment with Zaaheen: the free call, the fixed written quote, paying, confidentiality, the report, liability and UAE law.',
    sources: ['src/pages/consulting/terms.astro', 'src/layouts/Policy.astro', 'src/data/consulting.ts', 'src/data/site.ts'],
  },
  {
    path: '/consulting/privacy/',
    crumb: 'Privacy Policy',
    title: 'Privacy Policy · Zaaheen AI Readiness Assessment',
    description:
      'What Zaaheen collects when you enquire about an AI Readiness Assessment and during one, why, who helps us, how long we keep it and your rights.',
    sources: ['src/pages/consulting/privacy.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/consulting/refunds/',
    crumb: 'Cancellation and Refund Policy',
    title: 'Cancellation and Refund Policy · Zaaheen AI Readiness Assessment',
    description:
      'Paying for an AI Readiness Assessment in two halves, moving visits, cancelling before or after the first visit, and when Zaaheen refunds.',
    sources: ['src/pages/consulting/refunds.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/privacy/',
    parent: '/docs/',
    crumb: 'Privacy Policy',
    title: 'Privacy Policy · Zaaheen',
    description:
      'How Zaaheen handles your data: your memories stay encrypted on your own computer and never reach us. What your account holds, and your rights.',
    sources: ['src/pages/privacy.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/terms/',
    parent: '/docs/',
    crumb: 'Terms of Service',
    title: 'Terms of Service · Zaaheen',
    description:
      'The terms for using Zaaheen: your 30-day free trial, your subscription and how to cancel, and why your memories always stay yours, on your computer.',
    sources: ['src/pages/terms.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/refunds/',
    parent: '/docs/',
    crumb: 'Refund Policy',
    title: 'Refund Policy · Zaaheen',
    description:
      'Zaaheen refunds your latest payment in full if you ask within 14 days of being charged, on the monthly or yearly plan. How to cancel and how to ask.',
    sources: ['src/pages/refunds.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/ai-and-your-data/',
    parent: '/docs/',
    crumb: 'AI and Your Data',
    title: 'AI and Your Data · Zaaheen',
    description:
      'How Zaaheen uses AI: small models run on your own computer to find and tidy your memories. Nothing goes to an online AI, and nothing trains AI.',
    sources: ['src/pages/ai-and-your-data.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/security/',
    parent: '/docs/',
    crumb: 'Security',
    title: 'Security · Zaaheen',
    description:
      'How Zaaheen protects your memories: encrypted on your computer, a key that never leaves it, sign-in in your browser, and a server that holds none of them.',
    sources: ['src/pages/security.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/company/',
    parent: '/docs/',
    crumb: 'Company Information',
    title: 'Company Information · Zaaheen',
    description:
      'Zaaheen is the trading name of Zaaheen Artificial Intelligence Developing Services, licensed in Dubai. Our licence details and how to contact us.',
    sources: ['src/pages/company.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/licences/',
    parent: '/docs/',
    crumb: 'Open-source licences',
    title: 'Open-source licences · Zaaheen',
    description:
      'Zaaheen includes open-source software and AI models used under their own licences, such as MIT and Apache 2.0. How we honour them and where to find the notices.',
    sources: ['src/pages/licences.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/website-terms/',
    parent: '/docs/',
    crumb: 'Website Terms',
    title: 'Website Terms · Zaaheen',
    description:
      'The rules for using the Zaaheen website, Learn guides and Ask Zaaheen: general information, not advice; AI answers can be wrong; no scraping.',
    sources: ['src/pages/website-terms.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/knowledge-centre/terms/',
    crumb: 'Coaching Terms',
    title: 'Coaching Terms · Zaaheen Knowledge Centre',
    description:
      'The terms for booking private 1-to-1 AI coaching with Zaaheen: what a session is, paying, moving a session, refunds, your legal rights and how to complain.',
    sources: ['src/pages/knowledge-centre/terms.astro', 'src/layouts/Policy.astro', 'src/data/site.ts', 'src/data/coaching.ts'],
  },
  {
    path: '/knowledge-centre/booking-and-refunds/',
    crumb: 'Booking and Refund Policy',
    title: 'Booking and Refund Policy · Zaaheen Knowledge Centre',
    description:
      'How coaching bookings work: move your session once, free, up to 24 hours before, no refund for a change of mind or a missed session, and when we always refund.',
    sources: ['src/pages/knowledge-centre/booking-and-refunds.astro', 'src/layouts/Policy.astro', 'src/data/site.ts', 'src/data/coaching.ts'],
  },
  {
    path: '/knowledge-centre/contact/',
    crumb: 'Contact the Knowledge Centre',
    title: 'Contact the Knowledge Centre · Zaaheen Knowledge Centre',
    description:
      'How to reach the Zaaheen Knowledge Centre about a coaching session or booking, and what to include so we can help the first time.',
    sources: ['src/pages/knowledge-centre/contact.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  {
    path: '/knowledge-centre/privacy/',
    crumb: 'Coaching Privacy Notice',
    title: 'Coaching Privacy Notice · Zaaheen Knowledge Centre',
    description:
      'What Zaaheen collects when you book coaching, why, who helps us run it, how long we keep it, and your rights over your data.',
    sources: ['src/pages/knowledge-centre/privacy.astro', 'src/layouts/Policy.astro', 'src/data/site.ts'],
  },
  // The how-to guides (SEO-HANDOFF §1 step 6): one task per page, the answer
  // first, every step in the app's own words. Listed in GUIDES below.
  {
    path: '/docs/getting-started/',
    crumb: 'Getting started',
    heading: 'How to install and set up Zaaheen',
    title: 'Install and set up Zaaheen on Windows or Mac',
    description:
      'Install Zaaheen on Windows or Mac, create your account, choose where your memories live and connect your first AI app. Setting up takes about three minutes.',
    sources: ['src/pages/docs/getting-started.astro', 'src/layouts/Guide.astro'],
  },
  // Claude Desktop keeps the original address, so links already out there still
  // work; Claude Code has its own page (founder, session 79).
  {
    path: '/docs/connect-claude/',
    crumb: 'Connect Claude Desktop',
    heading: 'How to connect Claude Desktop to Zaaheen',
    title: 'Connect Claude Desktop to Zaaheen: shared AI memory',
    description:
      "Give the Claude app on your computer a private memory it shares with your other AI apps: one click in Zaaheen, then Install in Claude.",
    sources: ['src/pages/docs/connect-claude.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/docs/connect-claude-code/',
    crumb: 'Connect Claude Code',
    heading: 'How to connect Claude Code to Zaaheen',
    title: 'Connect Claude Code to Zaaheen: memory across sessions',
    description:
      'Give Claude Code a memory your other AI apps share: run one command in a terminal, and Zaaheen is there in every Claude Code project.',
    sources: ['src/pages/docs/connect-claude-code.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/docs/connect-cursor/',
    crumb: 'Connect Cursor',
    heading: 'How to connect Cursor to Zaaheen',
    title: 'Connect Cursor to Zaaheen: memory across sessions',
    description:
      'Give Cursor a memory that your other AI apps share: one click in Zaaheen, then Install in Cursor. How to check it worked, and the setting by hand.',
    sources: ['src/pages/docs/connect-cursor.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/docs/connect-chatgpt/',
    crumb: 'Connect ChatGPT',
    heading: 'How to connect ChatGPT to Zaaheen',
    title: 'Connect ChatGPT to Zaaheen: shared AI memory',
    description:
      'Connect the ChatGPT app for your computer to Zaaheen in Settings, Plugins, MCP, use it in a Work or Codex chat, and make ChatGPT check it.',
    sources: ['src/pages/docs/connect-chatgpt.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/docs/connect-codex/',
    crumb: 'Connect Codex',
    heading: 'How to connect Codex to Zaaheen',
    title: 'Connect Codex to Zaaheen: shared AI memory',
    description:
      "Give OpenAI's Codex a memory your other AI apps share: add Zaaheen's setting to config.toml, restart Codex, and check /mcp shows it connected.",
    sources: ['src/pages/docs/connect-codex.astro', 'src/layouts/Guide.astro'],
  },
  // The Pricing page's plan buttons open this (founder, session 107).
  {
    path: '/docs/subscribe/',
    crumb: 'How to subscribe',
    heading: 'How to subscribe to Zaaheen',
    title: `How to subscribe to Zaaheen: ${PLANS.monthly} or ${PLANS.yearly}`,
    description:
      `Create your account, download Zaaheen and start your ${TRIAL.days}-day free trial, then subscribe for ${PLANS.monthly} or ${PLANS.yearly} in the app or on your Account page.`,
    sources: ['src/pages/docs/subscribe.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/docs/connect-antigravity/',
    crumb: 'Connect Antigravity',
    heading: 'How to connect Antigravity to Zaaheen',
    title: 'Connect Antigravity to Zaaheen: shared AI memory',
    description:
      "Give Google's Antigravity a memory your other AI apps share: paste Zaaheen's setting into mcp_config.json, restart, and check it shows connected.",
    sources: ['src/pages/docs/connect-antigravity.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/docs/connect-other-apps/',
    crumb: 'Connect other AI apps',
    heading: 'How to connect other AI apps to Zaaheen',
    title: 'Connect other AI apps to Zaaheen with MCP',
    description:
      'Zaaheen works with any AI app that supports MCP. Which apps have their own guide, the setting to give any other app, and how to check it connected.',
    sources: ['src/pages/docs/connect-other-apps.astro', 'src/layouts/Guide.astro'],
  },
  // 0.3.10 (ADR-125): bring memories over from another AI app. English only
  // for now, like the release notes; the app's own labels throughout.
  {
    path: '/docs/import-memories/',
    crumb: 'Bring memories from another AI app',
    heading: 'How to bring your memories from another AI app',
    title: 'Bring your memories from ChatGPT, Claude or Gemini to Zaaheen',
    description:
      'Ask your old AI app one question, paste its answer into Zaaheen and keep only the facts you tick. You can undo an import, and nothing leaves your computer.',
    sources: ['src/pages/docs/import-memories.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/docs/troubleshooting/',
    crumb: 'Troubleshooting',
    heading: 'Fixing common problems with Zaaheen',
    title: 'Zaaheen troubleshooting: fix common problems',
    description:
      "What to do when an AI app doesn't use your Zaaheen memory, isn't listed as connected, or ChatGPT can't see it, and how to send us a record.",
    sources: ['src/pages/docs/troubleshooting.astro', 'src/layouts/Guide.astro'],
  },
  // What changed in each release (founder, session 87), from data/releases.ts.
  {
    path: '/docs/release-notes/',
    crumb: 'Release notes',
    heading: "What's new in Zaaheen: release notes",
    title: 'Zaaheen release notes: what changed in each version',
    description:
      'What is new and what was fixed in each version of the Zaaheen memory app for Windows and Mac, newest first, and how to update to the latest version.',
    sources: ['src/pages/docs/release-notes.astro', 'src/layouts/Guide.astro', 'src/data/releases.ts'],
  },
  {
    path: '/docs/contact/',
    contact: true,
    crumb: 'Contact us',
    heading: 'Contact Zaaheen',
    title: 'Contact us · Zaaheen',
    description:
      'Where to find answers about the Zaaheen memory app, how to email us, and what to include so we can help the first time.',
    sources: ['src/pages/docs/contact.astro', 'src/layouts/Guide.astro'],
  },
  {
    path: '/pricing/',
    title: `Pricing: ${PLANS.monthly} after ${TRIAL.days} days free · Zaaheen`,
    description:
      `Zaaheen pricing: ${TRIAL.days} days free with no card, then ${PLANS.monthly} or ${PLANS.yearly}. How Zaaheen compares with other AI memory tools and ChatGPT and Claude memory.`,
    sources: ['src/pages/pricing.astro', 'src/data/site.ts', 'src/data/pricing.ts'],
  },
  // Learn (founder, session 90 idea, plan approved s91: "yes partner start with
  // five articles"): answers to what people search for, first-hand and
  // fact-checked, each with an animation and a chart (founder rule, s91). Every
  // article is in LEARN too, which the hub and scripts/audit.mjs read.
  {
    path: '/learn/',
    crumb: 'Learn',
    title: 'Learn: AI memory across Claude, ChatGPT and Cursor · Zaaheen',
    description:
      'Plain answers about AI memory: how Claude, ChatGPT, Claude Code and Cursor remember you, and how to keep one memory across all of them.',
    sources: ['src/pages/learn/index.astro', 'src/data/site.ts'],
  },
  // The AI Readiness Assessment's guides for businesses (s129, LEARN_BUSINESS).
  {
    path: '/learn/ai-readiness-assessment-uae/',
    crumb: 'AI readiness assessment in the UAE',
    heading: 'AI readiness assessment in the UAE: what to expect',
    title: 'AI readiness assessment in the UAE: what to expect',
    description: 'What an AI readiness assessment covers for UAE and Gulf businesses, how it differs from a free online quiz, and how to check an adviser is independent.',
    sources: ['src/pages/learn/ai-readiness-assessment-uae.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/how-to-choose-an-ai-consultant-uae/',
    crumb: 'Choosing an AI consultant',
    heading: 'How to choose an AI consultant in the UAE',
    title: 'How to choose an AI consultant in the UAE',
    description: 'What to check before you hire an AI consultant in Dubai, Abu Dhabi or the Gulf: independence, method, a written quote, and the red flags.',
    sources: ['src/pages/learn/how-to-choose-an-ai-consultant-uae.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/dubai-ai-seal-explained/',
    crumb: 'Dubai AI Seal explained',
    heading: 'The Dubai AI Seal explained: what it is and who it is for',
    title: 'Dubai AI Seal explained: tiers, who can apply',
    description: 'The Dubai AI Seal classifies AI providers in six tiers, E to S. Who can apply, how it works, and what it means for businesses buying AI.',
    sources: ['src/pages/learn/dubai-ai-seal-explained.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/why-ai-projects-fail/',
    crumb: 'Why AI projects fail',
    heading: 'Why AI projects fail, and how to avoid it',
    title: 'Why AI projects fail, and how to avoid it',
    description: 'RAND, BCG, Deloitte and S&P Global agree: AI projects fail on the problem and the process, not the technology. What they found, and what to do first.',
    sources: ['src/pages/learn/why-ai-projects-fail.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/ai-vs-automation/',
    crumb: 'AI vs automation',
    heading: 'AI vs automation: which does your business need?',
    title: 'AI vs automation: which does your business need?',
    description: 'Automation follows fixed rules; AI reads, writes and judges. How to tell which one a task needs, and when the honest answer is neither.',
    sources: ['src/pages/learn/ai-vs-automation.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/where-ai-helps-your-business/',
    crumb: 'Where AI helps your business',
    heading: 'How to find where AI helps your business',
    title: 'How to find where AI helps your business',
    description: 'Map the work first, then score each step. A plain method to find where AI saves time, where simple automation wins, and where to leave things alone.',
    sources: ['src/pages/learn/where-ai-helps-your-business.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/ai-roi-before-you-buy/',
    crumb: 'AI ROI before you buy',
    heading: 'How to work out AI ROI before you buy',
    title: 'How to work out AI ROI before you buy',
    description: 'A plain method to estimate whether an AI tool will pay back: time the work, count the hours, add every cost, and find the payback month.',
    sources: ['src/pages/learn/ai-roi-before-you-buy.astro', 'src/layouts/Learn.astro'],
  },
  // The Gulf guides (s137, notes ai-assessment/RESEARCH-CONSULTING-SEO-S137.md):
  // searches UAE businesses type, each ending in the assessment's call.
  {
    path: '/learn/run-your-own-ai-model-uae/',
    crumb: 'Run your own AI model?',
    heading: 'Should your business run its own AI model? A UAE guide',
    title: 'Should your business run its own AI model? (UAE)',
    description: 'Public AI on a business plan, a UAE cloud region, or your own model on your own hardware: what each costs in dirhams, what it needs, and when it is a waste.',
    sources: ['src/pages/learn/run-your-own-ai-model-uae.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/chatgpt-customer-data-uae-law/',
    crumb: 'ChatGPT and customer data in the UAE',
    heading: 'Can you use ChatGPT with customer data in the UAE?',
    title: 'ChatGPT and customer data: UAE law in plain words',
    description: 'Is ChatGPT legal in the UAE, and can staff paste customer data into it? The PDPL, DIFC and ADGM rules in plain words, with a yes or no checklist.',
    sources: ['src/pages/learn/chatgpt-customer-data-uae-law.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/ai-policy-template-uae/',
    crumb: 'AI policy template',
    heading: 'AI policy for your company: a free template for UAE businesses',
    title: 'AI policy template for UAE companies (free)',
    description: 'A free AI usage policy template for UAE and Gulf businesses: what staff may and may not do with AI tools, mapped to the PDPL, DIFC rules and the UAE AI Charter.',
    sources: ['src/pages/learn/ai-policy-template-uae.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/copilot-vs-chatgpt-vs-claude-for-business/',
    crumb: 'Copilot vs ChatGPT vs Claude',
    heading: 'Copilot, ChatGPT, Claude or Gemini for your business? A Gulf buyer\'s guide',
    title: 'Copilot vs ChatGPT vs Claude vs Gemini for business',
    description: 'An independent comparison for UAE and Gulf businesses: price per seat in dirhams, data residency in the region, Arabic, and which fits which team.',
    sources: ['src/pages/learn/copilot-vs-chatgpt-vs-claude-for-business.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/ai-cost-uae-business/',
    crumb: 'What AI costs a UAE business',
    heading: 'What does AI really cost a UAE business? The full bill, in dirhams',
    title: 'What AI really costs a UAE business, in dirhams',
    description: 'Every line on an AI bill: seats, usage, integration, data clean-up, training and governance, with real published prices in AED and a worked example.',
    sources: ['src/pages/learn/ai-cost-uae-business.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/share-memory-between-chatgpt-and-claude/',
    crumb: 'Share memory between ChatGPT and Claude',
    heading: 'How to share memory between ChatGPT and Claude',
    title: 'How to share memory between ChatGPT and Claude',
    description:
      "ChatGPT and Claude each keep their own memory and can't read each other's. Three ways to carry what they know about you from one to the other.",
    sources: ['src/pages/learn/share-memory-between-chatgpt-and-claude.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/does-claude-code-remember-between-sessions/',
    crumb: 'Does Claude Code remember between sessions?',
    heading: 'Does Claude Code remember between sessions?',
    title: 'Does Claude Code remember between sessions? · Zaaheen',
    description:
      "Yes, within one project on one computer. What CLAUDE.md and Claude Code's auto memory keep, what loads each session, and what they don't carry.",
    sources: ['src/pages/learn/does-claude-code-remember-between-sessions.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/one-memory-across-claude-code-cursor-and-codex/',
    crumb: 'One memory across Claude Code, Cursor and Codex',
    heading: 'How to keep one memory across Claude Code, Cursor and Codex',
    title: 'One memory across Claude Code, Cursor and Codex · Zaaheen',
    description:
      "Claude Code, Cursor and Codex each keep their own memory. Share project rules with one AGENTS.md, and what's true about you with one shared memory.",
    sources: ['src/pages/learn/one-memory-across-claude-code-cursor-and-codex.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/ai-memory-tool-or-notes-file/',
    crumb: 'A memory tool or a notes file?',
    heading: 'Do you need an AI memory tool, or is a notes file enough?',
    title: 'AI memory tool or a notes file? An honest answer · Zaaheen',
    description:
      'For one project in one coding tool, CLAUDE.md or AGENTS.md is often enough. When a notes file stops being enough, and how to use both.',
    sources: ['src/pages/learn/ai-memory-tool-or-notes-file.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/switch-from-chatgpt-to-claude/',
    crumb: 'Switch from ChatGPT to Claude',
    heading: 'How to switch from ChatGPT to Claude without starting over',
    title: 'Switch from ChatGPT to Claude without starting over · Zaaheen',
    description:
      'Bring your ChatGPT memory, custom instructions and old chats to Claude: the steps, how long each takes, and how to never move them again.',
    sources: ['src/pages/learn/switch-from-chatgpt-to-claude.astro', 'src/layouts/Learn.astro'],
  },
  // Comparison pages (s94, founder: pages naming competitors, facts only; rules
  // in data/pricing.ts and the page's own header comment).
  {
    path: '/learn/ai-memory-apps-compared/',
    crumb: 'AI memory apps compared',
    heading: 'AI memory apps compared: which ones work across ChatGPT, Claude and Cursor',
    title: 'AI memory apps compared: Supermemory, Mem0 and more · Zaaheen',
    description:
      'Apps that give ChatGPT, Claude and Cursor one shared memory, compared on where memories are kept, setup and price, from each company\'s own site.',
    sources: ['src/pages/learn/ai-memory-apps-compared.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/chatgpt-memory-vs-claude-memory/',
    crumb: 'ChatGPT memory vs Claude memory',
    heading: 'ChatGPT memory vs Claude memory: how each one remembers you',
    title: 'ChatGPT memory vs Claude memory, side by side · Zaaheen',
    description:
      'How ChatGPT and Claude each remember you, what you can see and change, how they treat sensitive details, and what to do if you use both.',
    sources: ['src/pages/learn/chatgpt-memory-vs-claude-memory.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/mem0-alternative/',
    crumb: 'Mem0 alternative',
    heading: 'A Mem0 alternative for people who just use AI apps',
    title: 'Mem0 alternative: one private memory, no coding · Zaaheen',
    description:
      'Mem0 is memory for developers, kept in your Mem0 account. How Zaaheen differs, where Mem0 is the better choice, and where Zaaheen falls short.',
    sources: ['src/pages/learn/mem0-alternative.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/supermemory-alternative/',
    crumb: 'Supermemory alternative',
    heading: 'A Supermemory alternative that installs like a normal app',
    title: 'Supermemory alternative: encrypted, no terminal · Zaaheen',
    description:
      'Supermemory is a memory engine mostly for developers. How Zaaheen differs, where Supermemory is the better choice, and where Zaaheen falls short.',
    sources: ['src/pages/learn/supermemory-alternative.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/memoryplugin-alternative/',
    crumb: 'MemoryPlugin alternative',
    heading: 'A MemoryPlugin alternative that keeps your memories on your computer',
    title: 'MemoryPlugin alternative: memories on your computer · Zaaheen',
    description:
      'MemoryPlugin keeps one memory for 21+ AI tools on its service. How Zaaheen compares on storage, apps and price, and where each one is better.',
    sources: ['src/pages/learn/memoryplugin-alternative.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/best-memory-mcp-server-for-claude-code/',
    crumb: 'Memory servers for Claude Code',
    heading: 'Which memory MCP server should you use with Claude Code?',
    title: 'Best memory MCP server for Claude Code? The options · Zaaheen',
    description:
      'Anthropic\'s reference server, mcp-memory-service, Basic Memory, Mem0 and Zaaheen compared for Claude Code: setup, where memories live, cost.',
    sources: ['src/pages/learn/best-memory-mcp-server-for-claude-code.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/obsidian-vs-ai-memory-app/',
    crumb: 'Obsidian vs a memory app',
    heading: 'Obsidian or a memory app for your AI?',
    title: 'Obsidian as AI memory vs a memory app · Zaaheen',
    description:
      'Obsidian is notes you write; a memory app is written by your AI apps as you talk. What each is good at, what they cost, and using both.',
    sources: ['src/pages/learn/obsidian-vs-ai-memory-app.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/membase-alternative/',
    crumb: 'Membase alternative',
    heading: 'A Membase alternative that keeps your memory encrypted on your computer',
    title: 'Membase alternative: encrypted on your computer · Zaaheen',
    description:
      'Membase keeps memory on its hosted service, which it says is not end-to-end encrypted. How Zaaheen differs, and where each one is better.',
    sources: ['src/pages/learn/membase-alternative.astro', 'src/layouts/Learn.astro'],
  },
  {
    path: '/learn/import-ai-memory-safely/',
    crumb: 'Import AI memory safely',
    heading: 'How to import your AI memory safely: what each app checks before saving',
    title: 'Import your AI memory safely: the imports compared · Zaaheen',
    description:
      'Claude and Gemini can import your AI memory, but neither describes a check before saving. Zaaheen holds back passwords, card numbers and health lines first.',
    sources: ['src/pages/learn/import-ai-memory-safely.astro', 'src/layouts/Learn.astro', 'src/components/learn/ImportCheck.astro'],
  },
];

// The Learn articles, newest last, for the /learn/ hub and the "People also
// read" list under each article (founder, s91: "give the link of related article
// at the bottom.. like people also read"). `related`: the articles closest to
// this one, best first; the list tops up with the newest others to three.
// scripts/audit.mjs requires each article to be linked from at least one page
// besides the hub, to carry a chart and an animation, and, once there are two
// or more, to list others under "People also read".
export type LearnArticle = { path: string; summary: string; related: readonly string[] };
export const LEARN: readonly LearnArticle[] = [
  {
    path: '/learn/share-memory-between-chatgpt-and-claude/',
    summary:
      "They can't read each other's memory. Copy it across, use Claude's import, or give both apps one shared memory.",
    related: ['/learn/switch-from-chatgpt-to-claude/', '/learn/does-claude-code-remember-between-sessions/'],
  },
  {
    path: '/learn/does-claude-code-remember-between-sessions/',
    summary:
      'Yes, within one project on one computer. What CLAUDE.md and auto memory keep, what loads each session, and what they leave behind.',
    related: ['/learn/one-memory-across-claude-code-cursor-and-codex/', '/learn/share-memory-between-chatgpt-and-claude/'],
  },
  {
    path: '/learn/one-memory-across-claude-code-cursor-and-codex/',
    summary:
      'Each keeps its own memory. Share project rules through one AGENTS.md, and what they know about you through one shared memory.',
    related: ['/learn/ai-memory-tool-or-notes-file/', '/learn/does-claude-code-remember-between-sessions/', '/learn/share-memory-between-chatgpt-and-claude/'],
  },
  {
    path: '/learn/ai-memory-tool-or-notes-file/',
    summary:
      "Often enough for one project in one tool. Where a file falls short, and why you'll likely want both.",
    related: ['/learn/one-memory-across-claude-code-cursor-and-codex/', '/learn/does-claude-code-remember-between-sessions/'],
  },
  {
    path: '/learn/switch-from-chatgpt-to-claude/',
    summary:
      'Bring your ChatGPT memory, instructions and old chats to Claude, how long each step takes, and how to never move them again.',
    related: ['/learn/share-memory-between-chatgpt-and-claude/', '/learn/ai-memory-tool-or-notes-file/'],
  },
  {
    path: '/learn/ai-memory-apps-compared/',
    summary:
      'Five apps that give your AI apps one shared memory, side by side: where memories are kept, which apps they reach, setup and price.',
    related: ['/learn/share-memory-between-chatgpt-and-claude/', '/learn/ai-memory-tool-or-notes-file/'],
  },
  {
    path: '/learn/chatgpt-memory-vs-claude-memory/',
    summary: 'What each one draws on, what you can see and change, sensitive details, and what to do if you use both.',
    related: ['/learn/share-memory-between-chatgpt-and-claude/', '/learn/switch-from-chatgpt-to-claude/'],
  },
  {
    path: '/learn/mem0-alternative/',
    summary: 'Mem0 is built for developers and keeps memories in your Mem0 account. When an app on your own computer suits you better.',
    related: ['/learn/ai-memory-apps-compared/', '/learn/best-memory-mcp-server-for-claude-code/'],
  },
  {
    path: '/learn/supermemory-alternative/',
    summary: 'Supermemory is a memory engine mostly for developers. When an encrypted app with no terminal suits you better.',
    related: ['/learn/ai-memory-apps-compared/', '/learn/mem0-alternative/'],
  },
  {
    path: '/learn/memoryplugin-alternative/',
    summary: 'MemoryPlugin reaches 21+ AI tools from its own service. When keeping memories on your computer matters more.',
    related: ['/learn/ai-memory-apps-compared/', '/learn/share-memory-between-chatgpt-and-claude/'],
  },
  {
    path: '/learn/best-memory-mcp-server-for-claude-code/',
    summary: 'The free servers, Basic Memory, Mem0 and Zaaheen for Claude Code: setup, where memories live, and cost.',
    related: ['/learn/does-claude-code-remember-between-sessions/', '/learn/one-memory-across-claude-code-cursor-and-codex/'],
  },
  {
    path: '/learn/obsidian-vs-ai-memory-app/',
    summary: 'Notes you write versus a memory your AI apps write as you talk. What each is good at, the cost, and using both.',
    related: ['/learn/ai-memory-tool-or-notes-file/', '/learn/ai-memory-apps-compared/'],
  },
  {
    path: '/learn/membase-alternative/',
    summary: 'Membase keeps memory on its service in Singapore, sorted by OpenAI. When an encrypted app on your own computer suits you better.',
    related: ['/learn/ai-memory-apps-compared/', '/learn/supermemory-alternative/'],
  },
  {
    path: '/learn/import-ai-memory-safely/',
    summary: 'Claude, Gemini, ChatGPT, Copilot, the memory add-ons and Zaaheen compared on what gets checked before your old AI\'s memory is saved.',
    related: ['/learn/switch-from-chatgpt-to-claude/', '/learn/share-memory-between-chatgpt-and-claude/', '/learn/ai-memory-apps-compared/'],
  },
];

// The comparison pages (s94), listed under the Pricing page's comparison table,
// which also links each one from outside /learn/ (scripts/audit.mjs).
export const COMPARE_PAGES = [
  { path: '/learn/ai-memory-apps-compared/', label: 'AI memory apps compared' },
  { path: '/learn/chatgpt-memory-vs-claude-memory/', label: 'ChatGPT memory vs Claude memory' },
  { path: '/learn/mem0-alternative/', label: 'Mem0' },
  { path: '/learn/supermemory-alternative/', label: 'Supermemory' },
  { path: '/learn/memoryplugin-alternative/', label: 'MemoryPlugin' },
  { path: '/learn/membase-alternative/', label: 'Membase' },
  { path: '/learn/best-memory-mcp-server-for-claude-code/', label: 'Memory servers for Claude Code' },
  { path: '/learn/obsidian-vs-ai-memory-app/', label: 'Obsidian' },
  { path: '/learn/import-ai-memory-safely/', label: 'Importing AI memory safely' },
] as const;

// The Learn articles for businesses (s129): the AI Readiness Assessment's
// guides, English only, each ending with a call to book the free call
// (layouts/Learn.astro `business`). Kept apart from LEARN, whose articles are
// translated: the translated hubs and "People also read" lists read LEARN and
// would need a translation of each of these.
// In the research's publishing order (notes ai-assessment/RESEARCH-CONSULTING-SEO-S129.md).
export const LEARN_BUSINESS: readonly LearnArticle[] = [
  {
    path: '/learn/ai-readiness-assessment-uae/',
    summary: 'What an on-site AI readiness assessment covers in the UAE and the Gulf, how long it takes, and how to check an adviser is independent.',
    related: ['/learn/where-ai-helps-your-business/', '/learn/why-ai-projects-fail/'],
  },
  {
    path: '/learn/how-to-choose-an-ai-consultant-uae/',
    summary: 'Why no honest ranking exists, the checks and five questions to ask, and the red flags: commissions, reseller ties, tool-first pitches and no site visit.',
    related: ['/learn/ai-readiness-assessment-uae/', '/learn/where-ai-helps-your-business/'],
  },
  {
    path: '/learn/dubai-ai-seal-explained/',
    summary: 'What the Dubai AI Seal is, who can apply, what the E to S tiers mean, and how to use it when you choose an AI supplier.',
    related: ['/learn/how-to-choose-an-ai-consultant-uae/', '/learn/ai-readiness-assessment-uae/'],
  },
  {
    path: '/learn/why-ai-projects-fail/',
    summary: 'What RAND, BCG, Deloitte and S&P Global found about failed AI projects, and the steps to take before you spend anything.',
    related: ['/learn/where-ai-helps-your-business/', '/learn/ai-readiness-assessment-uae/'],
  },
  {
    path: '/learn/ai-vs-automation/',
    summary: 'Fixed rules and clean inputs need automation, not AI. How to tell which a task needs, and when to fix the process first.',
    related: ['/learn/where-ai-helps-your-business/', '/learn/ai-roi-before-you-buy/'],
  },
  {
    path: '/learn/where-ai-helps-your-business/',
    summary: 'Map how each team really works, time and score every step, and only the steps that score well become AI projects.',
    related: ['/learn/ai-vs-automation/', '/learn/why-ai-projects-fail/'],
  },
  {
    path: '/learn/ai-roi-before-you-buy/',
    summary: 'Time the work, count the hours a tool really saves, add every hidden cost, and find the month an AI tool pays back.',
    related: ['/learn/ai-cost-uae-business/', '/learn/why-ai-projects-fail/'],
  },
  {
    path: '/learn/run-your-own-ai-model-uae/',
    summary: 'Three ways to use AI with your data, what each costs in dirhams, why a UAE cloud region does not always keep prompts in the UAE, and when your own model is a waste.',
    related: ['/learn/chatgpt-customer-data-uae-law/', '/learn/ai-cost-uae-business/'],
  },
  {
    path: '/learn/chatgpt-customer-data-uae-law/',
    summary: 'What the PDPL, DIFC and ADGM rules mean for pasting customer data into ChatGPT, Copilot or Claude, and a yes or no checklist before you do.',
    related: ['/learn/ai-policy-template-uae/', '/learn/run-your-own-ai-model-uae/'],
  },
  {
    path: '/learn/ai-policy-template-uae/',
    summary: 'Why most UAE staff already use AI without rules, and a free template your company can copy, with each section tied to UAE law and guidance.',
    related: ['/learn/chatgpt-customer-data-uae-law/', '/learn/copilot-vs-chatgpt-vs-claude-for-business/'],
  },
  {
    path: '/learn/copilot-vs-chatgpt-vs-claude-for-business/',
    summary: 'Seat prices in dirhams, where each keeps your data in the Gulf, Arabic, and an independent view of which assistant suits which team.',
    related: ['/learn/ai-cost-uae-business/', '/learn/ai-policy-template-uae/'],
  },
  {
    path: '/learn/ai-cost-uae-business/',
    summary: 'Every line on the bill, from seats and usage to data clean-up and training, with published prices in AED and a worked example you can redo.',
    related: ['/learn/ai-roi-before-you-buy/', '/learn/copilot-vs-chatgpt-vs-claude-for-business/'],
  },
];

/** "People also read" under an article: its related ones first, then the newest others, three at most, from its own list. */
export const alsoRead = (path: string): LearnArticle[] => {
  const list = LEARN_BUSINESS.some((a) => a.path === path) ? LEARN_BUSINESS : LEARN;
  const self = list.find((a) => a.path === path);
  if (!self) throw new Error(`No LEARN entry for ${path}`);
  for (const r of self.related) if (!list.some((a) => a.path === r)) throw new Error(`${path} relates to ${r}, which is not in its list`);
  const picked = self.related.map((r) => list.find((a) => a.path === r) as LearnArticle);
  const rest = [...list].reverse().filter((a) => a.path !== path && !self.related.includes(a.path));
  return [...picked, ...rest].slice(0, 3);
};

// The policies, each on its own address (founder, session 67), in the order the
// Documents menu lists them. The footer (components/Footer.astro) links each,
// and scripts/audit.mjs POLICIES pins that: each page built and linked from
// every footer. Each also has a PAGES entry (title, description, sitemap).
export const POLICIES = [
  { path: '/terms/', label: 'Terms of Service' },
  { path: '/privacy/', label: 'Privacy Policy' },
  { path: '/refunds/', label: 'Refund Policy' },
  { path: '/ai-and-your-data/', label: 'AI and Your Data' },
  { path: '/security/', label: 'Security' },
  { path: '/company/', label: 'Company Information' },
  { path: '/licences/', label: 'Open-source licences' },
  { path: '/website-terms/', label: 'Website Terms' },
] as const;

// The coaching documents (founder, session 70: the Knowledge Centre shows
// coaching's own documents, never the app's). The Knowledge Centre's footer
// (components/Footer.astro, variant "coaching") links each entry marked live;
// the rest stay out of every page until their page is written and approved.
// Going live = write the page, add its PAGES entry, set live: true, and add its
// path to COACHING_POLICIES in scripts/audit.mjs, which then requires it.
export const COACHING_POLICIES: readonly { path: string; label: string; live: boolean }[] = [
  { path: '/knowledge-centre/terms/', label: 'Coaching Terms', live: true },
  { path: '/knowledge-centre/booking-and-refunds/', label: 'Booking and Refund Policy', live: true },
  { path: '/knowledge-centre/privacy/', label: 'Coaching Privacy Notice', live: true },
];

// The how-to guides, each on its own page under /docs/, in the order the
// Documents menu lists them. Each has a PAGES entry with a heading.
export const GUIDES = [
  { path: '/docs/getting-started/', label: 'Getting started' },
  { path: '/docs/subscribe/', label: 'How to subscribe' },
  { path: '/docs/connect-claude/', label: 'Connect Claude Desktop' },
  { path: '/docs/connect-claude-code/', label: 'Connect Claude Code' },
  { path: '/docs/connect-cursor/', label: 'Connect Cursor' },
  { path: '/docs/connect-chatgpt/', label: 'Connect ChatGPT' },
  { path: '/docs/connect-codex/', label: 'Connect Codex' },
  { path: '/docs/connect-antigravity/', label: 'Connect Antigravity' },
  { path: '/docs/connect-other-apps/', label: 'Connect other AI apps' },
  { path: '/docs/import-memories/', label: 'Bring memories from another AI app' },
  { path: '/docs/troubleshooting/', label: 'Troubleshooting' },
  { path: '/docs/release-notes/', label: 'Release notes' },
  { path: '/docs/contact/', label: 'Contact us' },
] as const;

// Where Zaaheen installs, as the connection settings show it. The app's Agents
// tab shows the path on each computer exactly (ADR-111), so the guides say
// "usually" and point there.
export const INSTALL_PATH = 'C:\\Program Files\\Zaaheen\\zaaheen.exe';
// The same on a Mac, with Zaaheen in the Applications folder (the app refuses
// to run from anywhere else).
export const MAC_INSTALL_PATH = '/Applications/Zaaheen.app/Contents/MacOS/zaaheen';

// The line that makes Claude, ChatGPT and Codex save to and check Zaaheen as
// well as their own memory: read from the desktop app itself (s82), so it is
// always the app's line word for word.
export const TIP_LINE = appWords().TIP_LINE;

// The Documents menu: how-to sections (anchors on /docs/) and the policies.
export const DOCS_SECTIONS = [
  { id: 'getting-started', title: 'Getting started' },
  { id: 'connecting', title: 'Connecting your AI apps' },
  { id: 'memories', title: 'Your memories' },
  { id: 'account', title: 'Account and subscription' },
  { id: 'support', title: 'Help' },
] as const;

/**
 * Every translated page (ADR-113 D3): its English page's entry, under the
 * language's folder, with the translated title, description, heading and crumb
 * from src/i18n/pages/<lang>.ts. Its own page file is the English one's under
 * src/pages/<lang>/. A missing translated field fails the build.
 */
const TRANSLATED_PAGES: PageEntry[] = TRANSLATIONS.flatMap((lang) =>
  TRANSLATED.map((en): PageEntry => {
    const base = PAGES.find((p) => p.path === en);
    if (!base) throw new Error(`i18n: ${en} is in TRANSLATED but has no PAGES entry`);
    const meta = PAGE_META[lang][en];
    if (!meta) throw new Error(`i18n: no ${lang} title and description for ${en} in src/i18n/pages/${lang}.ts`);
    const need = (field: 'heading' | 'crumb'): string | undefined => {
      if (!base[field]) return undefined;
      const value = meta[field];
      if (!value) throw new Error(`i18n: ${en} needs a ${lang} ${field} in src/i18n/pages/${lang}.ts`);
      return value;
    };
    return {
      ...base,
      path: `${LOCALES[lang].prefix}${en}`,
      title: meta.title,
      description: meta.description,
      heading: need('heading'),
      crumb: need('crumb'),
      parent: base.parent ? localize(base.parent, lang) : undefined,
      sources: [base.sources[0].replace(/^src\/pages\//, `src/pages/${lang}/`), ...base.sources.slice(1)],
    };
  }),
);

/** Every listed page in every language: the sitemap's set. */
export const ALL_PAGES: readonly PageEntry[] = [...PAGES, ...TRANSLATED_PAGES];

export const pageFor = (path: string): PageEntry => {
  const page = ALL_PAGES.find((p) => p.path === path);
  if (!page) throw new Error(`No PAGES entry for ${path}`);
  return page;
};

export const absolute = (path: string): string => new URL(path, SITE.origin).href;

/**
 * The breadcrumb trail: Home, each parent, then the page itself. A page's
 * parent is its `parent` if set (the policies: Documents), else the page one
 * level up its address (/knowledge-centre/terms/ → /knowledge-centre/). Empty
 * for the home page and top-level pages without a `parent`, where a trail adds
 * nothing. Rendered by components/Breadcrumbs.astro and, from the same data,
 * as BreadcrumbList JSON-LD (lib/seo.ts); scripts/audit.mjs requires the two to
 * match, and a trail on every nested and policy page.
 */
export const breadcrumbsFor = (page: PageEntry): { name: string; path: string }[] => {
  // A translated page's trail is its English page's, in its language: worked
  // out on the English path, then each step taken to the same language.
  const lang = langOf(page.path);
  const up = (p: PageEntry): string | undefined => {
    if (p.parent) return p.parent;
    const segments = englishPath(p.path).split('/').filter(Boolean);
    return segments.length >= 2 ? localize(`/${segments.slice(0, -1).join('/')}/`, lang) : undefined;
  };
  if (!up(page)) return [];
  const chain: PageEntry[] = [];
  for (let p: PageEntry | undefined = page; p; p = up(p) ? pageFor(up(p) as string) : undefined) {
    if (chain.includes(p)) throw new Error(`breadcrumb loop at ${p.path}`);
    chain.unshift(p);
  }
  return [
    { name: t(lang, 'Home'), path: localize('/', lang) },
    ...chain.map((p) => {
      if (!p.crumb) throw new Error(`PAGES entry ${p.path} needs a crumb: it is in a breadcrumb trail`);
      return { name: p.crumb, path: p.path };
    }),
  ];
};
