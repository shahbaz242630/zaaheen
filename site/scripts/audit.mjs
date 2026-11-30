// Post-build audit for zaaheen.com. Read-only. Exit 1 on any failure, so CI
// refuses to deploy a build that would hurt search or AI visibility.
//
//   node scripts/audit.mjs [distDir] [--release]      (default: dist)
//
// --release is the run for a build that will be published: it also refuses
// placeholder copy. Without it placeholders are only counted, so unwritten
// pages can still be built, previewed and reviewed.
//
// Each rule cites the policy it enforces in SEO-HANDOFF.md. Plain regex over our
// own generated HTML: no dependencies, and the markup is ours to keep simple.
import fs from 'node:fs';
import path from 'node:path';
import { expectedOffers, readComparisonDate } from './site-facts.mjs';
import { readDates, staleDates } from './page-dates.mjs';
import { phraseProblems, translationProblems } from './translations.mjs';
import { pageFolders, siteHeaders, siteRedirects } from './cloudflare-files.mjs';

const ORIGIN = 'https://zaaheen.com';
const ACCOUNT_ORIGIN = 'https://account.zaaheen.com';
const args = process.argv.slice(2);
const RELEASE = args.includes('--release');
const DIST = path.resolve(args.find((a) => !a.startsWith('--')) || 'dist');
const INDEXNOW_KEY = 'dc7e96914b463f8b38a2ca7309b9a25f';
// Pages that are never listed in search: no canonical, no JSON-LD, noindex,
// never in the sitemap (section 3, rule 2 names the 404 page as the only
// exception; /pay, Paddle's checkout page, is the second, SIGNIN-DESIGN §5;
// /signed-in, where the app sends the browser after a sign-in, the third, s83).
const UNLISTED = {
  '404.html': 'the 404 page',
  'pay/index.html': 'the pay page',
  'signed-in/index.html': 'the signed-in page',
};
// Section 3, rule 8: no third-party requests. The single exception is the pay
// page loading Paddle.js, which Paddle requires on its default payment link.
const THIRD_PARTY_ALLOWED = { 'pay/index.html': ['https://cdn.paddle.com/paddle/v2/paddle.js'] };
// The pay page's own CSP (public/pay/.htaccess), pinned: widening it is a
// reviewed change to this line, never a quiet edit to the server file. Why each
// Paddle source is there: the comment in public/pay/.htaccess (measured live).
const PAY_CSP =
  "default-src 'self'; script-src 'self' https://cdn.paddle.com; style-src 'self' 'unsafe-inline' https://*.paddle.com; img-src 'self' data:; " +
  "font-src 'self'; connect-src 'self' https://*.paddle.com; frame-src https://*.paddle.com; object-src 'none'; " +
  "frame-ancestors 'none'; base-uri 'self'; form-action 'self'";
// Every other page's CSP (public/.htaccess), pinned the same way. Only the
// Ask Zaaheen frame is allowed beyond 'self' (ADR-SEC-052 §3.5).
const SITE_CSP =
  "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; " +
  "frame-src https://ask.zaaheen.com; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";
// The policy pages (founder, session 67: each on its own address). Every page's
// footer links to each one: Paddle's domain review wants the Terms, Refund and
// Privacy pages clearly reachable, and Google and Clerk link to them directly.
const POLICIES = { '/terms/': 'Terms of Service', '/privacy/': 'Privacy Policy', '/refunds/': 'Refund Policy',
  '/ai-and-your-data/': 'AI and Your Data', '/security/': 'Security page', '/company/': 'Company Information',
  '/licences/': 'Open-source licences', '/website-terms/': 'Website Terms' };
// The Knowledge Centre (founder, session 70: coaching is "a completely separate
// thing") carries its own footer (data-footer="coaching", components/Footer.astro)
// on every page under COACHING_ROOT, and only there. That footer links Company
// Information (who is selling) and each coaching document below, and no other
// app policy. A coaching document is added here when it goes live
// (COACHING_POLICIES live: true in src/data/site.ts).
const COACHING_ROOT = 'knowledge-centre/';
const COACHING_POLICIES = { '/company/': 'Company Information', '/knowledge-centre/terms/': 'the Coaching Terms',
  '/knowledge-centre/booking-and-refunds/': 'the Booking and Refund Policy', '/knowledge-centre/privacy/': 'the Coaching Privacy Notice' };
// The AI Readiness Assessment (founder s129: "a completely different product
// line") carries its own footer (data-footer="consulting") on /consulting/ and
// every page under it, and only there. That footer links Company Information,
// each consulting document and consulting@ (its Contact us), and no app or
// coaching policy. Its documents are placeholders until written, which the
// --release run refuses, so they cannot be published early.
const CONSULTING_ROOT = 'consulting/';
const CONSULTING_CONTACT = 'mailto:consulting@zaaheen.com';
const CONSULTING_POLICIES = { '/company/': 'Company Information', '/consulting/terms/': 'the consulting Terms of Service',
  '/consulting/privacy/': 'the consulting Privacy Policy', '/consulting/refunds/': 'the consulting Cancellation and Refund Policy' };
const errors = [];
const fail = (where, msg) => errors.push(`${where}: ${msg}`);

if (!fs.existsSync(DIST)) {
  console.error(`audit: ${DIST} does not exist. Run the build first.`);
  process.exit(1);
}

const walk = (dir) =>
  fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const abs = path.join(dir, e.name);
    return e.isDirectory() ? walk(abs) : [path.relative(DIST, abs).split(path.sep).join('/')];
  });
const files = walk(DIST);
const read = (rel) => fs.readFileSync(path.join(DIST, rel), 'utf8');

// --- Required files (SEO-HANDOFF section 6) -------------------------------------
for (const rel of [
  'index.html', '404.html', 'robots.txt', 'sitemap.xml', 'llms.txt', '.htaccess', '_headers', '_redirects',
  'favicon.ico', 'favicon.svg', 'favicon-192.png', 'apple-touch-icon.png',
  'icon-192.png', 'icon-512.png', 'manifest.webmanifest', 'og-v3.png', `${INDEXNOW_KEY}.txt`,
  'pay/index.html', 'pay/.htaccess', '.well-known/security.txt',
  // s83: the app's sign-in redirect lands here; a missing page breaks its end.
  'signed-in/index.html',
  // s83: each footer's Contact us page.
  'docs/contact/index.html', 'knowledge-centre/contact/index.html',
  ...Object.keys(POLICIES).map((u) => `${u.slice(1)}index.html`),
  ...Object.keys(COACHING_POLICIES).map((u) => `${u.slice(1)}index.html`),
  ...Object.keys(CONSULTING_POLICIES).map((u) => `${u.slice(1)}index.html`),
]) {
  if (!files.includes(rel)) fail(rel, 'required file is missing from the build');
}

// --- /pay: Paddle's default payment link (SIGNIN-DESIGN §5) -----------------------
if (files.includes('pay/.htaccess')) {
  const conf = read('pay/.htaccess');
  const csps = [...conf.matchAll(/^\s*Header\s+always\s+set\s+Content-Security-Policy\s+"([^"]*)"\s*$/gim)].map((m) => m[1]);
  if (csps.length !== 1 || csps[0] !== PAY_CSP) fail('pay/.htaccess', 'the checkout CSP is not the pinned policy (PAY_CSP in scripts/audit.mjs)');
  if (!/^\s*Header\s+always\s+set\s+X-Robots-Tag\s+"noindex"\s*$/im.test(conf)) fail('pay/.htaccess', 'missing the X-Robots-Tag noindex header');
}
// A published build must take live payments: production, with a live token.
// Anything else (no config, the sandbox, a mixed pair) fails on release only,
// so previews and sandbox tests still build. Only while the app is on sale:
// with no installer link on the home page (RELEASE.available false in
// src/data/site.ts), the deploy leaves /pay out of the published site
// (site.yml, the same test), so its checkout settings do not matter yet.
// "On sale" = the home page has a link whose href starts with the installer
// host. An anchored attribute match, not a substring, so a mention of the host
// in text or inside another URL does not count.
const ON_SALE = files.includes('index.html') && /\shref="https:\/\/dl\.zaaheen\.com\//.test(read('index.html'));
if (RELEASE && ON_SALE && files.includes('pay/index.html')) {
  const html = read('pay/index.html');
  const env = (html.match(/\sdata-paddle-env="([^"]*)"/) || [])[1];
  const token = (html.match(/\sdata-paddle-token="([^"]*)"/) || [])[1] || '';
  if (env !== 'production' || !/^live_[a-zA-Z0-9]{27}$/.test(token)) {
    fail('pay/index.html', 'checkout is not set up for live payments (PUBLIC_PADDLE_ENVIRONMENT=production and a live_ client-side token)');
  }
}
// --- The account pages' entry points (AUTH-PAGES-DESIGN D1) -------------------------
// Sign-in and sign-up live on account.zaaheen.com (ACCOUNT in src/data/site.ts).
// Every page's header links there, and /sign-in, /sign-up forward there with
// any query string dropped: a temporary redirect, so it can be moved later.
// "Get started" (sign-up) only while the app is on sale (ON_SALE above): before
// that a new account has nothing to open, so the header must not link to
// sign-up at all (founder, session 75).
const ACCOUNT_LINKS = { 'bar-signin': ['Account', `${ACCOUNT_ORIGIN}/account/`], 'bar-start': ['Get started', `${ACCOUNT_ORIGIN}/sign-up/`] };
for (const rel of files.filter((f) => f.endsWith('.html'))) {
  const html = read(rel);
  if (!/\bbar-actions\b/.test(html)) continue;
  for (const [cls, [label, want]] of Object.entries(ACCOUNT_LINKS)) {
    const tag = (html.match(new RegExp(`<a\\b[^>]*\\b${cls}\\b[^>]*>`)) || [])[0];
    const href = tag && (tag.match(/\shref="([^"]*)"/) || [])[1];
    if (cls === 'bar-start' && !ON_SALE) {
      if (tag) fail(rel, `header "${label}" must not be a link while the app is not on sale (found ${href ?? 'an anchor'})`);
      continue;
    }
    if (href !== want) fail(rel, `header "${label}" must link to ${want} (found ${href ?? 'no link'})`);
  }
  const header = (html.match(/<header\b[\s\S]*?<\/header>/) || [''])[0];
  if (!ON_SALE && header.includes(`${ACCOUNT_ORIGIN}/sign-up/`)) fail(rel, 'the header links to sign-up while the app is not on sale');
  // The Mac launches with Windows (founder, session 78): while the download is
  // off, the header says both are coming.
  // A translated page says it in its own language (src/i18n/ui).
  const translatedPage = /^(es|pt|de|fr)\//.test(rel);
  const soon = translatedPage ? /<span class="bar-soon-long">[^<]+<\/span>/ : /<span class="bar-soon-long">Coming soon for Windows and Mac<\/span>/;
  if (!ON_SALE && !soon.test(header)) {
    fail(rel, 'the header must say "Coming soon for Windows and Mac" while the app is not on sale');
  }
}
// On sale, the home page offers both downloads: the Windows installer and the
// Mac disk image (founder, session 78).
if (ON_SALE) {
  const home = read('index.html');
  for (const [name, ext] of [['Windows installer', 'msi'], ['Mac disk image', 'dmg']]) {
    if (!new RegExp(`\\shref="https://dl\\.zaaheen\\.com/[^"]+\\.${ext}"`).test(home)) {
      fail('index.html', `the app is on sale but the home page does not link the ${name} (.${ext})`);
    }
  }
}
for (const rel of files.filter((f) => f.endsWith('.html'))) {
  const footer = (read(rel).match(/<footer\b[\s\S]*?<\/footer>/) || [''])[0];
  const hrefs = [...footer.matchAll(/<a\b[^>]*\shref="([^"]*)"/g)].map((m) => m[1]);
  const variant = (footer.match(/^<footer\b[^>]*\sdata-footer="([^"]*)"/) || [])[1];
  const coaching = variant === 'coaching';
  const inKc = rel.startsWith(COACHING_ROOT);
  if (inKc && !coaching) fail(rel, 'the Knowledge Centre must use the coaching footer (data-footer="coaching")');
  if (!inKc && coaching) fail(rel, 'the coaching footer is only for the Knowledge Centre');
  const consulting = variant === 'consulting';
  const inConsulting = rel.startsWith(CONSULTING_ROOT);
  if (inConsulting && !consulting) fail(rel, 'the AI Readiness Assessment must use the consulting footer (data-footer="consulting")');
  if (!inConsulting && consulting) fail(rel, 'the consulting footer is only for the AI Readiness Assessment');
  if (inConsulting || consulting) {
    if (!hrefs.includes(CONSULTING_CONTACT)) fail(rel, `the consulting footer must link to its contact address (${CONSULTING_CONTACT})`);
    for (const [url, name] of Object.entries(CONSULTING_POLICIES)) {
      if (!hrefs.includes(url)) fail(rel, `the consulting footer must link to ${name} (${url})`);
    }
    for (const [url, name] of [...Object.entries(POLICIES), ...Object.entries(COACHING_POLICIES)]) {
      if (!(url in CONSULTING_POLICIES) && hrefs.includes(url)) fail(rel, `the consulting footer must not link to ${name} (${url})`);
    }
    continue;
  }
  // s83: every footer links its own Contact us page.
  // A translated page's footer links the contact page in its language (ADR-113).
  const footLang = (rel.match(/^(es|pt|de|fr)\//) || [])[1];
  const contact = inKc || coaching ? '/knowledge-centre/contact/' : footLang ? `/${footLang}/docs/contact/` : '/docs/contact/';
  if (!hrefs.includes(contact)) fail(rel, `the footer must link to its Contact us page (${contact})`);
  if (inKc || coaching) {
    for (const [url, name] of Object.entries(COACHING_POLICIES)) {
      if (!hrefs.includes(url)) fail(rel, `the coaching footer must link to ${name} (${url})`);
    }
    for (const [url, name] of Object.entries(POLICIES)) {
      if (!(url in COACHING_POLICIES) && hrefs.includes(url)) fail(rel, `the coaching footer must not link to the app's ${name} (${url})`);
    }
    continue;
  }
  for (const [url, name] of Object.entries(POLICIES)) {
    if (!hrefs.includes(url)) fail(rel, `footer must link to the ${name} (${url})`);
  }
}
if (files.includes('.htaccess')) {
  const forward = 'RewriteRule ^sign-(in|up)/?$ https://account.zaaheen.com/sign-$1/? [R=302,L]';
  const lines = read('.htaccess').split(/\r?\n/).map((l) => l.trim());
  const siteCsps = [...read('.htaccess').matchAll(/^\s*Header\s+always\s+set\s+Content-Security-Policy\s+"([^"]*)"\s*$/gim)].map((m) => m[1]);
  if (siteCsps.length !== 1 || siteCsps[0] !== SITE_CSP) fail('.htaccess', 'the site CSP is not the pinned policy (SITE_CSP in scripts/audit.mjs)');
  const accountHost = new URL(ACCOUNT_ORIGIN).host;
  const hostsIn = (l) => [...l.matchAll(/https?:\/\/([^/\s?#]+)/gi)].map((m) => m[1].toLowerCase());
  const mentions = lines.filter((l) => !l.startsWith('#') && hostsIn(l).some((h) => h === accountHost));
  if (mentions.length !== 1 || mentions[0] !== forward) {
    fail('.htaccess', `/sign-in and /sign-up must forward to the account origin, exactly: ${forward}`);
  }
  // Cloudflare serves the same rules from _headers and _redirects
  // (ADR-SEC-047): exactly what scripts/cloudflare-files.mjs makes of the .htaccess files.
  const pay = files.includes('pay/.htaccess') ? read('pay/.htaccess') : null;
  let translated = null;
  try {
    translated = siteHeaders(read('.htaccess'), pay);
  } catch (e) {
    fail('.htaccess', e.message);
  }
  if (translated !== null && files.includes('_headers') && read('_headers') !== translated) {
    fail('_headers', 'not the translation of the .htaccess files (scripts/cloudflare-files.mjs); never edit it by hand');
  }
}
if (files.includes('_redirects') && read('_redirects') !== siteRedirects(pageFolders(files))) {
  fail('_redirects', 'not the pinned redirects (scripts/cloudflare-files.mjs)');
}

if (files.includes(`${INDEXNOW_KEY}.txt`) && read(`${INDEXNOW_KEY}.txt`).trim() !== INDEXNOW_KEY) {
  fail(`${INDEXNOW_KEY}.txt`, 'IndexNow key file does not contain its own key');
}

// --- security.txt (RFC 9116; LEGAL-DOCUMENTS-DESIGN, session 69) -------------------
// It must name our support address and must not have expired: an expired file
// tells researchers the contact is stale. RFC 9116 asks for an expiry less than
// a year ahead; this fails 30 days before it lapses, so it is renewed in time.
if (files.includes('.well-known/security.txt')) {
  const txt = read('.well-known/security.txt').replace(/\r/g, '');
  if (!/^Contact: mailto:customerservice@zaaheen\.com$/m.test(txt)) {
    fail('.well-known/security.txt', 'must have "Contact: mailto:customerservice@zaaheen.com"');
  }
  const expires = Date.parse((txt.match(/^Expires: (\S+)$/m) || [])[1] || '');
  const now = Date.now();
  if (!(expires > now + 30 * 86400000) || expires > now + 366 * 86400000) {
    fail('.well-known/security.txt', 'Expires must be between 30 days and a year from now; renew it');
  }
}

// --- Nothing private or build-internal is published ------------------------------
for (const rel of files) {
  const base = path.posix.basename(rel);
  if (/\.(md|map|mjs|ts|py|log)$/i.test(base) || /^(\.env.*|package(-lock)?\.json)$/i.test(base)) {
    fail(rel, 'private or build-internal file would be published');
  }
}

// --- robots.txt: never block anyone (section 3, rule 1) -------------------------
if (files.includes('robots.txt')) {
  const robots = read('robots.txt');
  if (!/^User-agent:\s*\*\s*$/im.test(robots)) fail('robots.txt', 'no "User-agent: *" group');
  if (/^\s*Disallow:\s*\S/im.test(robots)) fail('robots.txt', 'contains a Disallow rule; the policy is to allow every crawler');
  if (!robots.includes(`Sitemap: ${ORIGIN}/sitemap.xml`)) fail('robots.txt', 'missing the absolute Sitemap line');
}

// --- Pages -----------------------------------------------------------------------
const htmlFiles = files.filter((f) => f.endsWith('.html'));
const urlFor = (rel) => (rel === 'index.html' ? '/' : rel.endsWith('/index.html') ? `/${rel.slice(0, -10)}` : `/${rel}`);
const all = (html, re) => [...html.matchAll(re)];
const attr = (tag, name) => (tag.match(new RegExp(`\\s${name}="([^"]*)"`, 'i')) || [])[1];
const metaContent = (html, key, val) =>
  all(html, /<meta\b[^>]*>/gi).map((m) => m[0]).filter((t) => attr(t, key) === val).map((t) => attr(t, 'content'));

// --- The app's prices in JSON-LD (SEO-HANDOFF §1 step 2) ---------------------------
// Structured data may only restate what the page says, so the SoftwareApplication's
// offers must be exactly PRICES in src/data/site.ts: one Offer per plan, its
// billing period, the currency. While the app is on sale they must be there;
// while it is not, there is nothing to buy and they may be absent.
const OFFERS = expectedOffers();
// A tag becomes a space, not nothing, so no leftover pieces can join into a new tag;
// &amp; is decoded last, so "&amp;#39;" stays the literal text "&#39;".
const plainText = (s) => s.replace(/<[^>]*>/g, ' ').replace(/&#39;|&#x27;/g, "'").replace(/&amp;/g, '&').replace(/\s+/g, ' ').trim();
function checkOffers(rel, graph) {
  const app = graph.find((n) => n['@type'] === 'SoftwareApplication');
  if (!app) return;
  if (app.offers === undefined) {
    if (ON_SALE && rel === 'index.html') fail(rel, 'the app is on sale but its JSON-LD states no prices (offers from PRICES in src/data/site.ts)');
    return;
  }
  const got = (Array.isArray(app.offers) ? app.offers : [app.offers]).map((o) => ({
    price: Number(o?.price),
    priceCurrency: o?.priceCurrency,
    billingDuration: o?.priceSpecification?.billingDuration,
    specAgrees: Number(o?.priceSpecification?.price) === Number(o?.price) && o?.priceSpecification?.priceCurrency === o?.priceCurrency,
  }));
  const ok = got.length === OFFERS.length && got.every((g, i) => g.specAgrees && g.price === OFFERS[i].price
    && g.priceCurrency === OFFERS[i].priceCurrency && g.billingDuration === OFFERS[i].billingDuration);
  if (!ok) fail(rel, `JSON-LD offers do not match PRICES in src/data/site.ts (want ${OFFERS.map((o) => `${o.price} ${o.priceCurrency} ${o.billingDuration}`).join(', ')})`);
}

// --- Breadcrumbs (SEO-HANDOFF §1 step 3) ---------------------------------------------
// A nested page (two or more path levels) and every policy page (reached through
// the Documents menu: Home › Documents › the page) shows a visible trail and
// carries the same trail as BreadcrumbList JSON-LD: the same names, the same
// URLs, in order, from Home to the page itself. Other top-level pages carry
// neither. Markup that disagrees with the page is what Google's structured-data
// policy penalises.
function checkBreadcrumbs(rel, url, html, graph) {
  // A translated page nests like its English page: /es/products/ is top level.
  const englishUrl = url.replace(/^\/(es|pt|de|fr)(\/|$)/, '/');
  const needed = englishUrl.split('/').filter(Boolean).length >= 2 || url in POLICIES;
  // Found by its class: its label is in the page's language (ADR-113).
  const navs = all(html, /<nav\b[^>]*class="crumbs"[^>]*>([\s\S]*?)<\/nav>/gi);
  const lists = graph.filter((n) => n['@type'] === 'BreadcrumbList');
  if (!needed) {
    if (navs.length || lists.length) fail(rel, 'a top-level page must not carry a breadcrumb trail');
    return;
  }
  if (navs.length !== 1) { fail(rel, `a nested or policy page must show one breadcrumb trail (nav aria-label="Breadcrumb"), found ${navs.length}`); return; }
  if (lists.length !== 1) { fail(rel, `a nested or policy page must carry one BreadcrumbList in its JSON-LD, found ${lists.length}`); return; }
  const visible = all(navs[0][1], /<li\b[^>]*>([\s\S]*?)<\/li>/gi).map((li) => {
    const a = li[1].match(/<a\b[^>]*\shref="([^"]*)"[^>]*>([\s\S]*?)<\/a>/i);
    if (a) return { name: plainText(a[2]), item: `${ORIGIN}${a[1]}` };
    const cur = li[1].match(/<[^>]*\saria-current="page"[^>]*>([\s\S]*?)<\//i);
    return cur ? { name: plainText(cur[1]), item: `${ORIGIN}${url}`, current: true } : { name: plainText(li[1]), item: '', current: false };
  });
  const last = visible[visible.length - 1];
  // A translated page's trail starts at its language's home (/es/, ...).
  const home = `${ORIGIN}${url.slice(0, url.length - englishUrl.length + 1) || '/'}`;
  if (visible.length < 3 || visible[0].item !== home || !last?.current || !last.name
    || visible.slice(0, -1).some((v) => v.current)) {
    fail(rel, 'the breadcrumb trail must run from Home (/) to this page, the last item marked aria-current="page"');
  }
  const items = [...(lists[0].itemListElement || [])].sort((a, b) => a.position - b.position);
  const same = items.length === visible.length && items.every((it, i) =>
    it['@type'] === 'ListItem' && it.position === i + 1 && it.name === visible[i].name && it.item === visible[i].item);
  if (!same) fail(rel, 'the breadcrumb JSON-LD does not match the visible trail (names, URLs and order must be identical)');
}

// --- Guides (SEO-HANDOFF §1 step 6) --------------------------------------------------
// Every how-to guide under /docs/ is an Article written and published by the
// company, its headline exactly the page's H1, so what Google reads matches
// what the reader sees.
function checkArticle(rel, url, html, graph) {
  const segments = url.split('/').filter(Boolean);
  // Learn articles too (s91): the same Article, written by the company.
  if (!(segments.length === 2 && (segments[0] === 'docs' || segments[0] === 'learn'))) return;
  const articles = graph.filter((n) => n['@type'] === 'Article');
  // A contact page is a ContactPage with no Article (session 90).
  if (graph.some((n) => n['@type'] === 'ContactPage')) {
    if (articles.length) fail(rel, 'a contact page must not carry an Article');
    return;
  }
  if (articles.length !== 1) { fail(rel, `a guide must carry one Article in its JSON-LD, found ${articles.length}`); return; }
  const a = articles[0];
  const h1 = plainText((html.match(/<h1\b[^>]*>([\s\S]*?)<\/h1>/i) || [])[1] || '');
  if (a.headline !== h1) fail(rel, `the Article headline "${a.headline}" is not the page's H1 "${h1}"`);
  const org = `${ORIGIN}/#organization`;
  if (a.author?.['@id'] !== org || a.publisher?.['@id'] !== org) fail(rel, 'the Article author and publisher must be the company (the Organization @id)');
}

const indexable = [];
for (const rel of htmlFiles) {
  const html = read(rel);
  const url = urlFor(rel);
  const unlisted = UNLISTED[rel];

  const titles = all(html, /<title>([^<]*)<\/title>/gi).map((m) => m[1].trim());
  if (titles.length !== 1) fail(rel, `expected exactly one <title>, found ${titles.length}`);
  else if (titles[0].length < 10 || titles[0].length > 65) fail(rel, `title is ${titles[0].length} chars (keep 10-65)`);

  const descs = metaContent(html, 'name', 'description');
  if (descs.length !== 1) fail(rel, `expected exactly one meta description, found ${descs.length}`);
  else if (descs[0].length < 50 || descs[0].length > 160) fail(rel, `meta description is ${descs[0].length} chars (keep 50-160)`);

  const h1s = all(html, /<h1\b/gi).length;
  if (h1s !== 1) fail(rel, `expected exactly one <h1>, found ${h1s}`);

  // SEO audit (session 72): headings never skip a level (an H3 straight under
  // the H1), so the outline search and AI engines read is the one people see.
  const levels = all(html, /<h([1-6])\b/gi).map((m) => Number(m[1]));
  for (let i = 1; i < levels.length; i++) {
    if (levels[i] > levels[i - 1] + 1) { fail(rel, `heading level skipped: an <h${levels[i]}> follows an <h${levels[i - 1]}>`); break; }
  }

  const robotsMeta = metaContent(html, 'name', 'robots').join(',').toLowerCase();
  const canonicals = all(html, /<link\b[^>]*rel="canonical"[^>]*>/gi).map((m) => attr(m[0], 'href'));

  if (unlisted) {
    if (!robotsMeta.includes('noindex')) fail(rel, `${unlisted} must be noindex`);
    if (canonicals.length) fail(rel, `${unlisted} must not declare a canonical`);
  } else {
    indexable.push(url);
    // Section 3, rule 2: nothing that removes a page from search or AI answers.
    for (const bad of ['noindex', 'nosnippet', 'noarchive', 'nocache', 'none']) {
      if (robotsMeta.split(/[\s,]+/).includes(bad)) fail(rel, `robots meta contains "${bad}"`);
    }
    if (/data-nosnippet/i.test(html)) fail(rel, 'data-nosnippet hides text from snippets and AI answers');
    // SEO-HANDOFF §1 step 4: allow full-length snippets and large image previews.
    // Restricts nothing; without it Google may cap both.
    const directives = robotsMeta.split(/[\s,]+/).filter(Boolean);
    for (const want of ['max-snippet:-1', 'max-image-preview:large']) {
      if (!directives.includes(want)) fail(rel, `robots meta must allow "${want}"`);
    }
    if (canonicals.length !== 1) fail(rel, `expected exactly one canonical, found ${canonicals.length}`);
    else if (canonicals[0] !== `${ORIGIN}${url}`) fail(rel, `canonical ${canonicals[0]} is not ${ORIGIN}${url}`);

    for (const prop of ['og:title', 'og:description', 'og:url', 'og:image']) {
      const v = metaContent(html, 'property', prop);
      if (v.length !== 1 || !v[0]) fail(rel, `missing ${prop}`);
      else if ((prop === 'og:url' || prop === 'og:image') && !v[0].startsWith(`${ORIGIN}/`)) fail(rel, `${prop} is not an absolute ${ORIGIN} URL`);
    }

    const ld = all(html, /<script type="application\/ld\+json">([\s\S]*?)<\/script>/gi);
    if (ld.length !== 1) fail(rel, `expected one JSON-LD block, found ${ld.length}`);
    else {
      try {
        const graph = JSON.parse(ld[0][1])['@graph'];
        if (!Array.isArray(graph) || !graph.length) fail(rel, 'JSON-LD has no @graph');
        const types = graph.map((n) => n['@type']);
        for (const t of ['WebSite', 'Organization']) if (!types.includes(t)) fail(rel, `JSON-LD lacks ${t}`);
        // ContactPage is schema.org's WebPage for a contact page (session 90).
        if (!types.includes('WebPage') && !types.includes('ContactPage')) fail(rel, 'JSON-LD lacks WebPage');
        if (JSON.stringify(graph).match(/"(aggregateRating|review)"/)) fail(rel, 'JSON-LD claims ratings or reviews; a beta has none (section 3, rule 5)');
        checkOffers(rel, graph);
        checkBreadcrumbs(rel, url, html, graph);
        checkArticle(rel, url, html, graph);
      } catch (e) {
        fail(rel, `JSON-LD does not parse: ${e.message}`);
      }
    }
  }

  // Section 3, rule 3: links must be real in the HTML, never filled in by script.
  for (const m of all(html, /<a\b[^>]*>/gi)) {
    const href = attr(m[0], 'href');
    if (href === undefined || href === '' || href === '#') fail(rel, `anchor without a real href: ${m[0]}`);
  }

  // Section 3, rule 6: no third-party requests. Anchors may point anywhere;
  // anything the browser loads by itself must come from our own origin.
  for (const m of all(html, /<(script|link|img|iframe|source)\b[^>]*>/gi)) {
    const tag = m[0];
    if (/rel="canonical"/i.test(tag)) continue;
    const ref = attr(tag, 'src') ?? attr(tag, 'href');
    // A language version (ADR-113 D4) names a page; browsers fetch nothing for
    // it. Only our own pages, so a stray foreign alternate still fails.
    if (/rel="alternate"/i.test(tag) && attr(tag, 'hreflang') && ref?.startsWith(`${ORIGIN}/`)) continue;
    if (!ref || !/^(https?:)?\/\//i.test(ref)) continue;
    const allowed = m[1].toLowerCase() === 'script' && (THIRD_PARTY_ALLOWED[rel] || []).includes(ref);
    if (!allowed) fail(rel, `loads a third-party resource: ${ref}`);
  }

  for (const m of all(html, /<img\b[^>]*>/gi)) {
    if (attr(m[0], 'alt') === undefined) fail(rel, `image without alt: ${m[0]}`);
  }

  // The CSP in public/.htaccess allows only same-origin script and style files.
  // Anything inline would be silently blocked in the browser, so refuse it here.
  // "</script >" and "</script foo>" end a script too, so the end tag may
  // carry anything up to its ">".
  for (const m of all(html, /<script\b([^>]*)>([\s\S]*?)<\/script\b[^>]*>/gi)) {
    const isData = /type="application\/ld\+json"/i.test(m[1]);
    if (!isData && !/\ssrc="/i.test(m[1])) fail(rel, 'inline <script> would be blocked by the CSP');
  }
  if (/<style\b/i.test(html)) fail(rel, 'inline <style> would be blocked by the CSP');
  if (/\sstyle="/i.test(html)) fail(rel, 'inline style attribute would be blocked by the CSP');

  // Astro 7's whitespace handling once rendered "ChooseMore info". Catch a word
  // glued to an inline element's text.
  for (const m of all(html, /[A-Za-z]<(em|strong|a|span|code)\b/g)) {
    const at = m.index ?? 0;
    fail(rel, `missing space before <${m[1]}>: "${html.slice(Math.max(0, at - 20), at + 12)}"`);
  }

  // Internal links and assets must exist in the build.
  for (const m of all(html, /\s(?:href|src)="([^"]+)"/gi)) {
    let ref = m[1];
    if (/^(https?:|mailto:|tel:|data:|#)/i.test(ref)) continue;
    ref = ref.split('#')[0].split('?')[0];
    if (!ref) continue;
    const target = ref.startsWith('/') ? ref.slice(1) : path.posix.join(path.posix.dirname(rel), ref);
    const candidates = [target, `${target.replace(/\/$/, '')}/index.html`];
    if (target === '') candidates.push('index.html');
    if (!candidates.some((c) => files.includes(c))) fail(rel, `broken internal link or asset: ${m[1]}`);
  }
}

// --- sitemap.xml lists exactly the indexable pages ------------------------------
if (files.includes('sitemap.xml')) {
  const locs = all(read('sitemap.xml'), /<loc>([^<]+)<\/loc>/g).map((m) => m[1]);
  for (const loc of locs) {
    if (!loc.startsWith(`${ORIGIN}/`)) fail('sitemap.xml', `non-absolute or foreign <loc>: ${loc}`);
    else if (!indexable.includes(loc.slice(ORIGIN.length))) fail('sitemap.xml', `lists ${loc}, which is not a built indexable page`);
  }
  for (const url of indexable) {
    if (!locs.includes(`${ORIGIN}${url}`)) fail('sitemap.xml', `does not list the indexable page ${url}`);
  }
  for (const m of all(read('sitemap.xml'), /<lastmod>([^<]+)<\/lastmod>/g)) {
    if (Number.isNaN(Date.parse(m[1]))) fail('sitemap.xml', `unparseable lastmod ${m[1]}`);
    else if (Date.parse(m[1]) > Date.now() + 60_000) fail('sitemap.xml', `lastmod in the future: ${m[1]}`);
  }
}

// --- A page is never published after it last changed (SEO audit s105) -------------
// Both pairs a search engine reads: the article meta tags and the JSON-LD dates.
for (const rel of htmlFiles) {
  const html = read(rel);
  const meta = (p) => html.match(new RegExp(`<meta property="article:${p}" content="([^"]+)"`))?.[1];
  const pairs = [[meta('published_time'), meta('modified_time')]];
  for (const m of all(html, /"datePublished":"([^"]+)"[^}]*?"dateModified":"([^"]+)"/g)) pairs.push([m[1], m[2]]);
  for (const [published, modified] of pairs) {
    if (published && modified && Date.parse(published) > Date.parse(modified)) {
      fail(rel, `published ${published} is later than modified ${modified}`);
    }
  }
}

// --- Listed pages' dates follow their words (scripts/page-dates.mjs) -------------
// A page whose text changed since its recorded date, or a listed page with no
// date, would tell search engines something false; so would a sitemap date that
// is not the recorded one. The fix is always `npm run stamp`, never a hand edit.
{
  const dates = readDates();
  const { changed, gone } = staleDates(DIST, indexable, dates);
  for (const u of changed) fail(`${u.slice(1)}index.html`, dates[u] ? 'the page text changed since its date: run npm run stamp' : 'the page has no recorded date: run npm run stamp');
  for (const u of gone) fail('src/data/page-dates.json', `records ${u}, which is not a built listed page: run npm run stamp`);
  if (files.includes('sitemap.xml')) {
    const lastmods = Object.fromEntries(all(read('sitemap.xml'), /<loc>https:\/\/zaaheen\.com([^<]*)<\/loc>\s*(?:<lastmod>([^<]*)<\/lastmod>)?/g).map((m) => [m[1], m[2]]));
    for (const u of indexable) {
      if (dates[u] && lastmods[u] !== dates[u].date) fail('sitemap.xml', `lastmod for ${u} is ${lastmods[u] ?? 'missing'}, not its recorded date ${dates[u].date}`);
    }
  }
  // Freshness: a page whose words have not changed in a year is worth a genuine
  // review. A note, not a failure: old can be right.
  const year = 365 * 86400000;
  for (const u of indexable) {
    if (dates[u] && Date.now() - Date.parse(dates[u].date) > year) console.log(`audit: note: ${u} has not changed in over a year; review it`);
  }
}

// --- The Pricing comparison is re-checked every three months (session 69) ---------
// It names other companies' prices and practices, sourced on CHECKED_ON. A stale
// claim about a competitor is the risk, so the build fails once it is 92 days old,
// the way security.txt fails before it lapses.
{
  const checked = readComparisonDate();
  if (Date.now() - checked.getTime() > 92 * 86400000) {
    fail('src/data/pricing.ts', `the competitor comparison was last checked on ${checked.toDateString()}: re-check every row and its source, then update CHECKED_ON`);
  }
}

// --- No absolute security claims (SEO-HANDOFF section 3a) ---------------------------
// "Unhackable", "100% secure" and the like are claims no one can keep, and the
// kind regulators and reviewers quote back. Negated uses ("no system is 100%
// secure") are allowed: they are the honest version.
const ABSOLUTE = /\b(?:uncrackable|unhackable|unbreakable|bullet-?proof|military-grade|100% (?:secure|safe|private)|(?:completely|fully|totally|perfectly) (?:secure|safe)|impossible to (?:hack|break|crack))\b/gi;
for (const rel of files.filter((f) => /\.html$|^llms\.txt$/i.test(f))) {
  const text = plainText(read(rel).replace(/<script\b[\s\S]*?<\/script\b[^>]*>/gi, ' '));
  for (const m of text.matchAll(ABSOLUTE)) {
    const at = m.index ?? 0;
    if (/\b(?:no|not|never|nothing|nobody)\b[^.]{0,30}$/i.test(text.slice(Math.max(0, at - 40), at))) continue;
    fail(rel, `absolute security claim "${m[0]}": "${text.slice(Math.max(0, at - 30), at + 40)}"`);
  }
}

// --- No em dashes in anything a visitor or crawler reads (section 3a, rule 6) ----
// The founder's copy rule: an em dash, or a spaced en dash standing in for one,
// reads as "AI wrote this". An en dash inside a number range (45–65) is fine.
// Page text, titles, descriptions, JSON-LD and llms.txt are all read, so all count.
for (const rel of files.filter((f) => /\.(html|txt|xml)$/i.test(f))) {
  const text = read(rel);
  for (const m of text.matchAll(/—|\s–\s/g)) {
    const at = m.index ?? 0;
    const around = text.slice(Math.max(0, at - 30), at + 30).replace(/\s+/g, ' ');
    fail(rel, `em dash in published text; rewrite the sentence: "${around}"`);
  }
}

// --- Learn articles (s91) ---------------------------------------------------------
// Founder rule (s91): every article carries a chart and an animation, and reads
// as written by a person: no em dashes (above) and none of the stock phrases
// that give machine-written text away. Each is also linked from at least one
// page outside /learn/, so no article is reachable only through the hub. An
// article whose chart is still a [Placeholder] passes here; the release run
// refuses the placeholder itself (below).
const AI_TELLS = /\b(?:delve[sd]?|delving|tapestry|in today's (?:fast-paced|digital|ever-changing)|ever-evolving|game-?changer|unlock(?:s|ing)? the (?:power|potential)|seamless(?:ly)?|navigate the (?:complexities|world)|in the realm of|it's not just|not only .{1,40} but also|elevate your|look no further|harness(?:es|ing)? the power|robust|leverage[sd]?|embark|in conclusion|in summary)\b/gi;
{
  // Every language's articles (ADR-113): /learn/x/ and /es/learn/x/ alike. The
  // stock-phrase list is English, so it only reads the English ones.
  const LEARN_ARTICLE = /^(?:(es|pt|de|fr)\/)?learn\/[^/]+\/index\.html$/;
  // Each page's link targets, read once: with five languages, re-reading every
  // page for every article made the audit (and its tests) many times slower.
  const hrefCache = new Map();
  const hrefsOf = (file) => {
    if (!hrefCache.has(file)) hrefCache.set(file, new Set(all(read(file), /\shref="([^"#]*)/gi).map((m) => m[1])));
    return hrefCache.get(file);
  };
  const learnPages = htmlFiles.filter((f) => LEARN_ARTICLE.test(f));
  for (const rel of learnPages) {
    const lang = rel.match(LEARN_ARTICLE)[1];
    const learnRoot = lang ? `${lang}/learn/` : 'learn/';
    const main = (read(rel).match(/<main\b[^>]*>([\s\S]*)<\/main>/i) || [])[1] || '';
    const pending = main.includes('[Placeholder]');
    if (!main.includes('<figure class="chart"') && !pending) fail(rel, 'a Learn article needs a chart (components/learn/BarChart.astro)');
    if (!main.includes('<figure class="flow"')) fail(rel, 'a Learn article needs an animation (components/learn/MemoryFlow.astro)');
    const text = plainText(main);
    for (const m of lang ? [] : text.matchAll(AI_TELLS)) {
      const at = m.index ?? 0;
      fail(rel, `stock phrase "${m[0]}" reads as machine-written; rewrite: "${text.slice(Math.max(0, at - 30), at + 40)}"`);
    }
    const url = urlFor(rel);
    const linked = htmlFiles.some((other) => !other.startsWith(learnRoot) && hrefsOf(other).has(url));
    if (!linked) fail(rel, `no page outside /${learnRoot} links to this article: link it where it answers a question (the home FAQ, a guide)`);
    // Founder (s91): related articles at the bottom, under "People also read"
    // (its label is in the page's language).
    if (learnPages.length > 1) {
      const also = (main.match(/<nav class="learn-more" aria-label="[^"]*">([\s\S]*?)<\/nav>/) || [])[1] || '';
      // Plain prefix match on the links, no pattern built from a path.
      const others = all(also, /\shref="([^"]*)"/gi).map((m) => m[1]);
      if (!others.some((h) => h.startsWith(`/${learnRoot}`) && h.length > learnRoot.length + 1 && h.endsWith('/'))) {
        fail(rel, 'a Learn article needs a People also read list linking other articles in its language');
      }
    }
  }
}

// --- Placeholder copy never goes live (section 3, rule 6) ------------------------
// Unwritten copy carries visible "[Placeholder]" text (components/Placeholder.astro).
// A crawler would cache it as fact, so a build that will be published refuses it.
const placeholders = [];
for (const rel of files.filter((f) => /\.(html|txt|xml)$/i.test(f))) {
  const text = read(rel);
  for (const m of text.matchAll(/\[Placeholder\]/g)) {
    const at = m.index ?? 0;
    // The placeholder's own text: up to the next tag, capped for a readable line.
    const snippet = text.slice(at).split('<')[0].replace(/\s+/g, ' ').slice(0, 80).trim();
    placeholders.push({ rel, snippet });
  }
}
if (RELEASE) {
  for (const { rel, snippet } of placeholders) fail(rel, `placeholder text would be published: "${snippet}"`);
}

// --- Translations keep up with the English (ADR-113 D6, scripts/translations.mjs) -
// Every translated page exists in every language, names all its language
// versions, and was translated from the English page as it reads today.
for (const [where, message] of [...translationProblems(DIST), ...(await phraseProblems())]) fail(`translations ${where}`, message);

if (errors.length) {
  console.error(`audit: ${errors.length} problem(s) in ${DIST}\n`);
  for (const e of errors) console.error(`  - ${e}`);
  // exitCode, not exit(): exiting at once after the dictionaries' dynamic
  // import (phraseProblems) aborts Node on Windows with a libuv assertion,
  // which turns "1 problem" into a crash code.
  process.exitCode = 1;
} else {
  console.log(`audit: OK. ${htmlFiles.length} page(s), ${files.length} file(s), ${indexable.length} in the sitemap.`);
  if (placeholders.length) {
    console.log(`audit: ${placeholders.length} placeholder(s) left in ${new Set(placeholders.map((p) => p.rel)).size} file(s). Fine for a preview; a --release run refuses them.`);
  }
}
