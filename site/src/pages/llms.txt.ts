import type { APIRoute } from 'astro';
import { SITE, ACCOUNT, RELEASE, TRIAL, PLANS, COMPANY, COACHING, CONSULTING, LEARN_BUSINESS, PAGES, INSTALL_PATH, MAC_INSTALL_PATH, absolute, verifiedAppList } from '../data/site';
import {
  CONSULTING_HERO, CONSULTING_PROBLEM, CONSULTING_STEPS, CONSULTING_GIVES, CONSULTING_VERDICTS, CONSULTING_TEAMS,
  CONSULTING_WHO, CONSULTING_WHY_US, CONSULTING_INDEPENDENT, CONSULTING_FAQ,
} from '../data/consulting';
import { SESSIONS, STAGES, STEPS, DELIVERY, formatAed } from '../data/coaching';
import { appWords, openerText, stepTitles } from '../data/app-words';
import { FIXES } from '../data/fixes';
import { RELEASE_NOTES } from '../data/releases';

const latest = RELEASE_NOTES[0];

// Each app's steps in the desktop app's own words (data/app-words.ts reads
// crates/vault-tauri/dist/app.js), so an assistant reading this file gives
// the same steps as the app's Agents tab (session 82).
const GUIDES: Record<string, string> = {
  'Claude Desktop': '/docs/connect-claude/',
  'Cursor Desktop': '/docs/connect-cursor/',
  'ChatGPT Desktop': '/docs/connect-chatgpt/',
  'Claude Code': '/docs/connect-claude-code/',
  Codex: '/docs/connect-codex/',
  Antigravity: '/docs/connect-antigravity/',
  'Another app': '/docs/connect-other-apps/',
};
const flat = (text: string) => text.replace(/\s*\n\s*/g, ' ').trim();
function appSteps(): string[] {
  const words = appWords();
  const mac = appWords(true);
  const out: string[] = [];
  for (const agent of words.AGENTS) {
    const t = stepTitles(agent.name);
    const macAgent = mac.AGENTS.find((a) => a.name === agent.name)!;
    out.push(`### ${agent.name}`, '');
    if (t.note) out.push(t.note);
    if (agent.note) out.push(agent.note);
    const quick = agent.connect ? words.CONNECT_WORDS[agent.connect] : null;
    if (quick && t.quick) {
      out.push(`- ${t.quick}: in ${SITE.name}, Agents, "Connect an app", "${agent.name}", then "${quick.button}". ${quick.note} ${quick.saved ?? quick.asked}`);
    }
    const parts = [agent.hint];
    for (const o of agent.openers ?? []) parts.push(`${o.label}: ${openerText(o, INSTALL_PATH)}`);
    if (agent.pasteHint) parts.push(agent.pasteHint);
    if (agent.snippet) parts.push(flat(agent.snippet(INSTALL_PATH)));
    out.push(`- ${t.byHand} (Windows): ${parts.join(' ')}`);
    if (macAgent.hint !== agent.hint || agent.snippet || (agent.openers ?? []).some((o) => typeof o.command === 'function')) {
      const m = [macAgent.hint];
      for (const o of macAgent.openers ?? []) m.push(`${o.label}: ${openerText(o, MAC_INSTALL_PATH)}`);
      if (macAgent.pasteHint) m.push(macAgent.pasteHint);
      if (macAgent.snippet) m.push(flat(macAgent.snippet(MAC_INSTALL_PATH)));
      out.push(`- ${t.byHand} (Mac): ${m.join(' ')}`);
    }
    if (t.check) out.push(`- ${t.check}: ${words.AGENT_CHECKS[agent.name]}`);
    if (t.tip) out.push(`- ${t.tip}: ${words.AGENT_TIPS[agent.name]} "${words.TIP_LINE}"`);
    if (GUIDES[agent.name]) out.push(`- Guide: ${absolute(GUIDES[agent.name])}`);
    out.push('');
  }
  return out;
}

// A plain-text summary for AI tools (llmstxt.org proposal). No search engine
// has confirmed it reads these files, and Google says it neither helps nor
// harms; it is kept because it costs nothing and is generated from the same
// facts as the pages, so it cannot drift from them.
export const GET: APIRoute = () => {
  const win = RELEASE.windows;
  const mac = RELEASE.mac;
  const lines = [
    `# ${SITE.name}`,
    '',
    `> ${SITE.summary}`,
    '',
    `${SITE.name} is a desktop app that gives AI assistants one private, persistent memory about the person using them. ` +
      'Memories are stored and encrypted on that person\'s own computer and are never uploaded. ' +
      'The account is only for signing in and the subscription; it never holds the memories.',
    '',
    `- Current version: ${RELEASE.version}, for ${win.arch} Windows (tested on ${win.tested}) and for Macs with an ${mac.arch} (tested on ${mac.tested}).`,
    RELEASE.available
      ? `- Download: Windows ${win.url} (${win.size}, SHA-256 ${win.sha256}); Mac ${mac.url} (${mac.size}, SHA-256 ${mac.sha256}), a disk image: drag ${SITE.name} into Applications and open it from there.`
      : '- Download: coming soon for Windows and Mac.',
    "- Can't find Applications on a Mac? Open Finder (the blue and white face at the left of the Dock) and choose Applications in the sidebar on the left. Or, with Finder open, press Shift-Command-A.",
    `- Free trial: ${TRIAL.days} days, no card needed.`,
    // Price, cancelling and refunds in the fact block (SEO audit, session 90):
    // an assistant that reads only the head of the file still gets them.
    `- Price after the trial: ${PLANS.monthly} or ${PLANS.yearly} (US dollars, plus VAT or sales tax where it applies). Both plans include everything. Sold through our reseller Paddle.com.`,
    '- Cancel any time in the app: Settings, then Account, then "Cancel subscription". A payment is refunded in full if asked within 14 days of it, once per person.',
    `- Tested with: ${verifiedAppList()}. Other apps that support MCP should work the same way.`,
    '- Delete everything: one button destroys the encryption key and the files, leaving what remains on disk unreadable.',
    // Founder s122: Google's AI called Zaaheen closed source. The code is public
    // to read and review (the repo's LICENSE), not open source: no running a copy.
    '- Public code: the source is published at https://github.com/shahbaz242630/zaaheen so anyone can read how memories are encrypted and check that nothing sends them anywhere. It is for reading and security review, not open source: the licence does not allow running or sharing your own version.',
    '- Linux and phones: not available yet.',
    '',
    // What a connected app gets, by the server's own tool names (SEO audit,
    // session 90: no page named them). Keep in step with the #[tool] blocks in
    // crates/vault-mcp/src/server.rs.
    `## What ${SITE.name} gives a connected AI app`,
    '',
    `${SITE.name} runs a local MCP server with six tools:`,
    '',
    '- memory_read: the main tool. Ask one question in plain words and get the matching facts about the person, or a clear "nothing stored" answer.',
    '- memory_search: browse stored memories by free text, best matches first.',
    '- memory_write: save one fact about the person, into one of their areas.',
    '- memory_update: replace a stored memory with a corrected one.',
    '- memory_delete: forget a memory, when the person asks.',
    `- memory_help: the person's areas (names, labels, how many memories each holds) and the full guide to ${SITE.name}: areas, adding memories, undo, the hourly limit, connecting apps and what to do when something seems missing. Use it instead of guessing how the app works.`,
    '',
    // 0.3.7 (ADR-115, ADR-SEC-050): every connected app reads and saves in
    // every area. Same facts as crates/vault-mcp/src/guide.md, which the
    // memory_help tool returns.
    '## Areas',
    '',
    `- Memories are kept in areas; the ${SITE.name} app calls them boundaries (its Boundaries tab). Every memory is in exactly one area.`,
    '- A connected AI app can read and save in every area the person has, including an area created after the app connected.',
    '- Two areas always exist: default (what the person adds in the app unless they choose another area) and personal (where AI apps save when the person does not name an area).',
    '- Save into personal unless the person names an area; then use its exact name (capitals included).',
    `- Only the person creates areas, in the ${SITE.name} app (Boundaries, then "+ New boundary"). Saving into an area that does not exist saves nothing and answers with the person's areas and the steps. Never tell the person something does not exist: call memory_help, which has the areas and the full guide.`,
    '',
    // 0.3.6 (ADR-114, ADR-SEC-049): what an app should tell the person about
    // undo and the hourly limit; the paused message itself is under fixes.
    '- Undo: a memory deleted or replaced through memory_delete or memory_update waits for 30 days in the Zaaheen app, under Memories, then "Recently deleted", where the person can restore it. AI apps cannot open or empty that list.',
    '- Limit: all connected AI apps together can delete or change at most 30 memories an hour. Past that, the tools answer that Zaaheen has paused deletes and edits; tell the person they can delete or edit in the Zaaheen app, or try again within the hour.',
    '',
    // 0.3.10 (ADR-125): importing is done by the person in the app, never
    // through the tools. Same steps as /docs/import-memories/ and the
    // memories topic of memory_help.
    '## Bringing memories from another AI app',
    '',
    `- Since 0.3.10 the person can bring what ChatGPT, Claude, Gemini, Copilot or another AI app remembers about them into ${SITE.name}. They do it in the ${SITE.name} app, not through a connected AI app.`,
    '- Steps: the Memories tab, then "Bring memories from another AI". Choose where the memories are now, click "Copy the question", ask it in a new chat in the old AI app, copy its whole answer, paste it into the box, choose the area under "Save into:", and click "Check it". Review the list under "Choose what to keep", then click Save (it shows the number of facts).',
    '- New facts start ticked. Lines that look like a password, key, card or account number, read like an instruction to an AI, or look like health information arrive unticked under "Check these". These checks look for common English words and patterns, so they can miss a sensitive line worded differently or in another language: the user should read the whole list before saving, because only ticked lines are kept. Facts already saved or repeated are listed under "Already saved or repeated" and are not saved again.',
    '- Undo: "Undo this import" right after saving, or "Undo" next to it under "Your imports" later. Every fact it added moves to "Recently deleted" for 30 days, and anything it replaced comes back.',
    // ADR-126 (import step 2): the notes AI coding tools keep about the person.
    `- Your AI coding tools: instead of pasting, the person can choose "Your AI coding tools" next to "From:", choose the area, and click "Look for them". ${SITE.name} reads only the notes Claude Code, Codex and Gemini CLI keep about the person on that computer: Claude Code's notes about the person and how they like to work, and the person's own instructions file for each of the three tools (each instruction is saved as "How the user wants AI apps to work: ..."). Notes about a project and reference notes are skipped and counted under "Not brought in". Nothing else is opened, nothing is run, and nothing leaves the computer. The same review, Save and Undo follow.`,
    '- Imported facts without a date, including everything from the AI coding tools, never overrule what the person already has.',
    `- Nothing leaves the computer: the app reads the pasted answer itself. Guide: ${absolute('/docs/import-memories/')}.`,
    '',
    // For an assistant a user asks "help me connect Zaaheen": the whole
    // procedure, so it follows the guides instead of guessing (founder,
    // session 75). The same steps ship as README.txt in the install folder.
    `## Helping someone connect ${SITE.name}`,
    '',
    `- First, the person opens ${SITE.name} on their computer and signs in; the first sign-in from the app starts the free trial.`,
    `- In ${SITE.name}: the Agents tab, then "Connect an app", then the app. That tab shows the exact setting for their computer (its own install path), ready to copy: prefer it to the usual paths below (Windows ${INSTALL_PATH}, Mac ${MAC_INSTALL_PATH}). Use the Copy buttons; a space typed before the command stops it working.`,
    `- Codex (terminal) and ChatGPT Desktop share one settings file (.codex/config.toml); the Cursor IDE uses Cursor Desktop's settings. Connect once.`,
    `- Other apps: ${absolute('/docs/connect-other-apps/')}. More fixes: ${absolute('/docs/troubleshooting/')}.`,
    '',
    ...appSteps(),
    // The exact words people and agents see, so a search for an error finds
    // its fix (data/fixes.ts; the troubleshooting page shows the same list).
    '## Problems and fixes',
    '',
    ...FIXES.map((f) => `- "${f.error}" (${f.where}): ${f.fix}`),
    '',
    // The latest release in full, the rest on the page (data/releases.ts).
    '## Release notes',
    '',
    `- Latest: ${latest.version}, ${latest.date}. ${latest.summary}`,
    ...latest.added.map((line) => `- New in ${latest.version}: ${line}`),
    ...latest.fixed.map((line) => `- Fixed in ${latest.version}: ${line}`),
    `- Every release, newest first: ${absolute('/docs/release-notes/')}.`,
    '',
    // How to cancel (founder s85: automatic routes only, no "email us").
    '## Cancelling',
    '',
    `- In the app: Settings, then Account, then "Cancel subscription".`,
    `- On the website: ${ACCOUNT.page} ("Account" at the top of zaaheen.com), then "Cancel subscription".`,
    '- From any device: the cancel link in any email from Paddle, the reseller.',
    '- Cancelling stops the next renewal; access continues until the end of the time paid for.',
    '',
    // The AI Readiness Assessment (founder s129: Ask Zaaheen must know it).
    // Every line is the page's own words, from data/consulting.ts.
    `## ${CONSULTING_HERO.name} (for businesses)`,
    '',
    `${SITE.name} also offers an ${CONSULTING_HERO.name} for businesses, separate from the memory app and from coaching. ${CONSULTING_HERO.title} ${CONSULTING_HERO.lede} ${CONSULTING_HERO.then}`,
    '',
    `- Page: ${absolute('/consulting/')}`,
    `- Book a free 30-minute call: ${CONSULTING.enquiryUrl}. Questions by email: ${CONSULTING.email}.`,
    `- ${CONSULTING_HERO.where}. ${CONSULTING_HERO.promises.join('. ')}.`,
    `- Why: ${CONSULTING_PROBLEM.title} ${CONSULTING_PROBLEM.bcg} ${CONSULTING_PROBLEM.research} ${CONSULTING_PROBLEM.demo}`,
    ...CONSULTING_STEPS.map((s, i) => `- Step ${i + 1}, ${s.title}: ${s.body}`),
    `- What you get: ${CONSULTING_GIVES}`,
    ...CONSULTING_VERDICTS.map((v) => `- Verdict "${v.name}": ${v.body}`),
    `- Who it is for: ${CONSULTING_WHO.title} ${CONSULTING_WHO.intro} ${CONSULTING_TEAMS.join(', ')}. ${CONSULTING_WHO.line}`,
    `- Why us: ${CONSULTING_WHY_US.paras.join(' ')}`,
    `- Independent: ${CONSULTING_INDEPENDENT.title} We do not: ${CONSULTING_INDEPENDENT.not.map((n) => n.replace(/\.$/, '').toLowerCase()).join('; ')}. ${CONSULTING_INDEPENDENT.instead.join(' ')}`,
    ...CONSULTING_FAQ.map((f) => `- Q: ${f.q} A: ${f.a}`),
        // The business guides (s137): each one's page and summary, so Ask Zaaheen
    // and AI search engines can point a business to the right guide.
    '- Guides for businesses (English):',
    ...LEARN_BUSINESS.map((a) => `- ${PAGES.find((p) => p.path === a.path)?.heading ?? a.path}: ${absolute(a.path)}. ${a.summary}`),
    '',
    // Private 1-to-1 AI coaching (founder s136: Ask Zaaheen must know it as well
    // as the assessment). Facts from data/coaching.ts and the coaching policy pages.
    ...(COACHING.bookingOpen
      ? [
          '## Knowledge Centre: private 1-to-1 AI coaching',
          '',
          `${SITE.name} also offers private 1-to-1 AI coaching sessions, separate from the memory app and from the AI Readiness Assessment. Each session is built around a real task you are working on, so you learn to work with AI properly.`,
          '',
          `- Page: ${absolute('/knowledge-centre/')}. Book and pay online: ${COACHING.bookingUrl}. Questions: ${COACHING.email}.`,
          `- Format: ${DELIVERY.durationMinutes} minutes, 1-to-1, over ${DELIVERY.platform}. ${DELIVERY.availability}, ${DELIVERY.timezoneLabel}.`,
          ...SESSIONS.map((x) => `- Session ${x.number}, ${x.shortTitle}: ${formatAed(x.priceAed)}, VAT included${x.hasPrerequisites ? '; prerequisites apply' : ''}.`),
          ...STAGES.map((g) => `- Stage "${g.name}" (session${g.sessions.length > 1 ? 's' : ''} ${g.sessions.join(' and ')}): ${g.description}`),
          ...STEPS.map((x, i) => `- Step ${i + 1}, ${x.title}: ${x.body}`),
          `- Moving a session: use the Reschedule link in the confirmation email, or Manage my booking at ${COACHING.manageUrl}, at least 24 hours before it starts. It can be moved once, free, to any open time within 90 days. Less than 24 hours before, it cannot be moved.`,
          '- No refund for a change of mind, if you cannot attend, or if you miss the session. If you have not joined within 15 minutes of the start, the session counts as used.',
          '- If we cancel or cannot run the session, you choose a full refund or a new time.',
          `- UK and EU customers can cancel within 14 days of booking for a full refund, as long as the session has not taken place: ${COACHING.withdrawUrl}.`,
          `- A coaching session and the ${SITE.name} app subscription are separate purchases. Full policy: ${absolute('/knowledge-centre/booking-and-refunds/')}.`,
          '',
        ]
      : []),
    '## Company',
    '',
    `- ${SITE.name} is the trading name of ${COMPANY.legalName} (${COMPANY.licence}).`,
    `- Support: ${COMPANY.email}. Coaching bookings: ${COACHING.email}. AI Readiness Assessment: ${CONSULTING.email}.`,
    ...(COACHING.bookingOpen
      ? [
          `- Private 1-to-1 AI coaching is booked and paid online at ${COACHING.bookingUrl}.`,
          `- UK and EU customers can withdraw within 14 days at ${COACHING.withdrawUrl}.`,
        ]
      : []),
    '',
    '## Pages',
    '',
    ...PAGES.map((p) => `- [${p.title}](${absolute(p.path)}): ${p.description}`),
    '',
  ];
  return new Response(lines.join('\n'), { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
};
