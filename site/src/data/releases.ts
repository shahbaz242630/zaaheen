// What changed in each public release (founder, session 87: "a page where we
// publish bugs, errors, issues and fixed on which release"). Shown on
// /docs/release-notes/ and, for the latest release, in llms.txt. Newest first.
// The first entry must be the version the download buttons offer
// (RELEASE.version in site.ts): the page refuses to build otherwise.
// Plain words, the app's own labels, no internals and no vendor names; a
// security fix is described only once the fixed version is out.
export interface ReleaseNote {
  version: string;
  /** The day it went on zaaheen.com, YYYY-MM-DD. */
  date: string;
  /** One sentence. */
  summary: string;
  added: string[];
  fixed: string[];
}

export const RELEASE_NOTES: ReleaseNote[] = [
  {
    version: '0.3.11',
    date: '2026-12-16',
    summary: 'Bring in what your AI coding tools already know about you, with no copy and paste.',
    added: [
      'Bring memories from your AI coding tools. Under Memories, click the "Bring memories from another AI" card, choose "Your AI coding tools" and click "Look for them". Zaaheen reads the notes Claude Code keeps about you and your own instructions file for Claude Code, Codex and Gemini CLI, then shows the same lists to check before anything is saved.',
      'Each instruction from those files is saved as how you want AI apps to work, so every AI app you connect follows it.',
      'A clearer Memories tab. Add a memory, Bring memories from another AI and Recently deleted are now cards under the search, and each opens on a page of its own with "← Memories" (or the Esc key) to come back. When you bring memories in, Save stays at the bottom of the window with "Select all" beside it.',
    ],
    fixed: [
      'Lines in Persian, Urdu, Arabic and many other languages, and lines with emoji, are now brought in exactly as written, and no longer marked for checking because of the invisible characters these languages need.',
      'The import screen no longer shows the word "null" before you choose an app, or under an empty list.',
    ],
  },
  {
    version: '0.3.10',
    date: '2026-12-09',
    summary: 'Bring your memories over from another AI app, and a steadier nightly tidy-up.',
    added: [
      'Bring your memories from another AI app. Under Memories, click "Bring memories from another AI", choose ChatGPT, Claude, Gemini, Copilot or another AI, and copy the question Zaaheen gives you. Ask it in your old AI, paste its whole answer back into Zaaheen, and check the list. Only the facts you tick are saved.',
      'Lines that look like a password, read like an instruction to an AI, or mention health arrive unticked under "Check these", so you decide about them first.',
      'You can undo a whole import with one click. Every fact it added moves to Recently deleted, where you can restore it for 30 days.',
    ],
    fixed: [
      'The nightly tidy-up now works through a large backlog a little at a time, so it finishes reliably.',
      'When two memories are merged, the merged one now keeps the newest date.',
      'Memories that your AI apps actually use are kept fresh, and are never archived as unused.',
      'Security update to the part of the app that reads data.',
    ],
  },
  {
    version: '0.3.9',
    date: '2026-11-14',
    summary: 'Security updates to the parts Zaaheen is built on, and a clearer log when your subscription pauses the automatic tidy-up.',
    added: [],
    fixed: [
      "When your subscription ends, Zaaheen's log now says that the automatic tidy-up is paused until you subscribe. Before, the log said nothing, so it was hard to tell why your memories were not being tidied.",
      'Security updates to the parts Zaaheen is built on: the updater, the window the app runs in, the local database and the connection to your AI apps. This version includes them.',
    ],
  },
  {
    version: '0.3.8',
    date: '2026-10-29',
    summary: 'Zaaheen now updates itself: it downloads new versions quietly, and you choose when to restart.',
    added: [
      'Automatic updates. Zaaheen checks for a new version when it starts and once a day. It downloads it in the background, checks that it really comes from us, and then shows "Zaaheen [version] is ready" with a "Restart to update" button. Nothing is installed until you press it.',
      'When you press "Restart to update", Zaaheen safely closes your memories, installs the new version and opens again by itself.',
      'On Windows, Windows asks once whether to allow the change. On a Mac with a standard (non-administrator) account, your Mac asks for an administrator\'s password.',
      'One last time by hand: install this version from zaaheen.com yourself. From then on, new versions come to you.',
      'A Cancel button while you sign in, in case you change your mind while the browser is open.',
    ],
    fixed: [
      '"Delete everything" and "Delete my account" now wait if your memories are about to move to a new folder, and the page asks you to restart Zaaheen first. Before, deleting at that moment could leave the move pointing at a folder that no longer exists.',
      'Saving the app\'s logs to a network folder is now refused, the same rule that already keeps "Download my memories" on your own computer.',
    ],
  },
  {
    version: '0.3.7',
    date: '2026-10-26',
    summary: 'Memories you add in the Zaaheen app now reach your AI apps, and you choose an area for each one.',
    added: [
      'Every AI app you connect can now read and save in every area (Boundaries), including areas you create later.',
      'When you add a memory, choose its area under "Area". "Keep this memory" stays off until you choose one.',
      'The Boundaries page lists every area, including personal, where your AI apps save. "+ New boundary" explains that it creates an empty area and how to fill it.',
      'AI apps can ask Zaaheen for a guide to the app and your list of areas, so they can walk you through anything step by step.',
      'If you ask an AI app to save into an area that does not exist, it tells you and shows how to create it. AI apps cannot create areas themselves.',
    ],
    fixed: [
      'A memory you added in the Zaaheen app could not be found by your AI apps, because it went into an area they could not read. They can now, including memories added before this update.',
      "The app's own search did not include memories saved by your AI apps. It now searches every area.",
    ],
  },
  {
    version: '0.3.6',
    date: '2026-10-24',
    summary: 'Undo a delete or an edit for 30 days, a limit on changes by AI apps, and fixes for the Mac.',
    added: [
      'Recently deleted, in Memories. When you or an AI app deletes or changes a memory, the earlier version waits there for 30 days. "restore" brings it back; "delete now" or "Empty Recently deleted" erases it sooner. After 30 days it is erased for good.',
      'AI apps together can delete or change at most 30 memories an hour. After that Zaaheen tells the app to pause, and you can still delete or edit anything yourself in the Zaaheen app.',
      'Delete everything and Delete my account also empty Recently deleted.',
      'The links above your memories (Recently deleted, + Add a memory) are easier to see, and About Zaaheen now comes last in Settings.',
    ],
    fixed: [
      'On a Mac, Zaaheen left a crash report each time it closed in the background, and the nightly tidy-up was marked as failed even when it had finished. No memories were lost. Both are fixed.',
      'When an AI app gave up waiting for an answer, Zaaheen could still finish that work, so the next question from your apps occasionally waited longer than it should. Zaaheen now drops it. Answers were always right; this only affected speed.',
      'Two parts Zaaheen is built on had security fixes published while 0.3.6 was being prepared. This version includes them.',
      'The installers are now built and signed under stricter checks, with the signing key used only after the app is fully built.',
    ],
  },
  {
    version: '0.3.5',
    date: '2026-10-06',
    summary: 'Security fixes from our own audit.',
    added: [],
    fixed: [
      "An AI app could change a memory that was kept away from it. It can now change only the memories it's allowed to see.",
      "Zaaheen's log file could record words from your memories or your searches. It no longer does.",
      'The name an AI app gives itself when it saves a memory is now cleaned and shortened, and shown as not verified.',
      'Zaaheen now checks your plan with our server each time it starts and once a day, instead of relying on the record kept on your computer.',
    ],
  },
  {
    version: '0.3.4',
    date: '2026-10-06',
    summary: 'A fix to setting up again after deleting an account.',
    added: [],
    fixed: [
      'After Delete my account, setting up again without closing Zaaheen left your AI apps unable to reach it until the app was reopened. They now connect straight away.',
    ],
  },
  {
    version: '0.3.3',
    date: '2026-10-05',
    summary:
      'Cancel your subscription from the app, tidy-up switched on from the start, and fixes to closing Zaaheen and to setting up again after deleting an account. (0.3.2 was a test version and was never offered for download.)',
    added: [
      'Cancel subscription in Settings, then Account, for paid plans. It also names the other ways to cancel: the Account page on zaaheen.com, and the cancel link in any email about your subscription.',
      'Setup now has "Keep my vault tidy automatically" switched on, so Zaaheen tidies your memories every day at 3 am. "Not now" is still one click away.',
      'After paying, Zaaheen checks again as soon as you come back to its window, and "Not now" ends the wait if you closed the checkout without paying.',
      'A subscription you start or cancel on the website, or an account you delete there, shows in the app when you open Settings or come back to its window.',
      'Settings shows the version plainly, for example "Zaaheen 0.3.3".',
    ],
    fixed: [
      'Close Zaaheen did nothing on the lock screen, after Delete everything, and after Delete my account. It now closes the app.',
      'After Delete my account, signing in again skipped setup, so the nightly tidy-up was not set up again. Zaaheen now starts like a new install.',
      'The last screen of Delete my account now says plainly that all the memories on this computer are deleted, and Done takes you back to the welcome screen.',
    ],
  },
  {
    version: '0.3.1',
    date: '2026-10-03',
    summary: 'Fixes for deleting on a Mac and for the newest Claude Code.',
    added: [
      'Signing in ends on a zaaheen.com page that tells you to go back to the app.',
      'When something goes wrong, Zaaheen points your AI app to its help and fixes at zaaheen.com/llms.txt.',
    ],
    fixed: [
      'On a Mac, Delete everything and Delete my account stopped before deleting anything. They now delete your memories and the key that protects them.',
      'The newest Claude Code refused every answer from Zaaheen ("missing required resultType"). Claude Code now saves and recalls normally.',
    ],
  },
  {
    version: '0.3.0',
    date: '2026-10-01',
    summary: 'The first public release, for Windows and Mac.',
    added: [
      'One private memory for your AI apps, encrypted and kept on your own computer.',
      'Connects Claude Desktop, Claude Code, Cursor, ChatGPT, Codex, Antigravity and other apps that support MCP.',
      'A 30-day free trial with no card, then a monthly or yearly plan.',
      'Tidying up, which merges near-duplicate memories, and Delete everything in one step.',
    ],
    fixed: [],
  },
];
