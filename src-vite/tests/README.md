# Frontend tests

`catalogue.test.mjs` exercises the production single-catalogue Backup/Restore
handlers, legacy backup selection, and reversible root/child folder exclusion.
Native preservation/rollback tests live in `t_storage::catalogue`; compiled
round trips and owner-catalogue comparisons are recorded under LAP-122.

`libraryNavigation.test.mjs` exercises the production Library keyboard handlers:
Left/Right, Up/Down, list boundaries, incomplete rows, grouped geometry, editable
fields, dialogs and sidebar focus. It also verifies that keyboard selection is
sent to the native photo frame after selection changes and native-view creation.
Shift-range cases verify that a plain arrow returns to one photo, clears prior
selection IDs/flags, cancels pending/queued range work and starts the next range
at the new active photo.
Keep these checks in the normal test run. Native painting and scrolling also
require the compiled Windows application check recorded in `docs/regression-suite.txt`.
The navigation suite also checks person-scoped Filmstrip queries, selected-photo
identity across layouts, Ignored/review from Info, and cancellable suggestion-count
jumps within the selected person's section. Compiled checks are PEOPLE-07.

`startup.test.mjs` verifies that backend state restoration cannot override
Folders startup, and secondary windows preserve navigation. The navigation suite
also checks that Folders waits for row layout before jumping and suppresses
People scroll reports during that initial jump.
`folderPosition.test.mjs` covers stable photo anchors, deletion/reordering,
separate Folders selection, view/library isolation, debounced saves and close-time
flushing with in-flight metadata. Native window-width restoration and compiled
People/Search close/reopen checks are recorded in BOOT-12.
`folderDisplay.test.mjs` covers Compact list / Folder tree branch visibility,
path-boundary parents, nested collapse state, filter/favorite context, and
Left/Right expansion versus selection. Collapsing a branch preserves its photos
and cursor. A native config test verifies saved branches survive serialization.
Startup also waits for positioned content before revealing the main window,
including maximized/fullscreen restoration. A corrupt database reveals its
recovery screen without waiting for an unmounted grid. Native frame refreshes
after show/retile preserve the viewport; ordinary keyboard navigation still
reveals its selection. Compiled startup visibility checks are recorded in BOOT-10.
`sidebarStartup.test.mjs` separately checks the left column: Folders positioning
and rail highlight, asynchronous list growth, clamped scroll, manual interaction,
navigation changes and pagination bounds. Trusted scrollbar dragging is checked
in the compiled VM application; see BOOT-09 in the regression record.
`editorReview.test.mjs` covers Escape from both
colour pickers, their Cancel actions and the eyedropper cursor.

Run `node --test --test-concurrency=1 tests/*.test.mjs` from `src-vite`, with the project's provisioned
Node dependencies. Browser tests also need an existing Python environment with
Playwright (tested with 1.58.0) and a Chromium-based browser.

Set `LAPCASA_TEST_PYTHON` to that environment's interpreter and
`LAPCASA_TEST_BROWSER` to the browser executable. The tests launch a private,
headless instance and close it after each case. They do not download browsers,
install packages, or read an existing browser profile.

For one browser case, `LAPCASA_TEST_SCREENSHOT` optionally saves its final `#app` crop.
Serial test files avoid running the portability guard's nested browser suite alongside a second copy.

The Settings driver and assertions live here in the repository. No workstation
scripts directory or fixed interpreter location is required.
