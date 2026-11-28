// Exercise the Library's production keyboard handlers and native selection handoff.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { parse } from '@vue/compiler-sfc';
import { ref, watch, nextTick, effectScope } from 'vue';

const source = fs.readFileSync(process.env.LAPCASA_NAVIGATION_SOURCE
  || new URL('../src/components/Content.vue', import.meta.url), 'utf8');
const ast = ts.createSourceFile('Content.ts', parse(source).descriptor.scriptSetup.content,
  ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
function declaration(name) {
  const node = ast.statements.find(s => ts.isFunctionDeclaration(s) ? s.name?.text === name :
    ts.isVariableStatement(s) && s.declarationList.declarations.some(d => d.name.getText(ast) === name));
  assert.ok(node, `Missing production declaration: ${name}`);
  return node.getText(ast);
}
function evaluate(code, bindings) {
  return new Function(...Object.keys(bindings), ts.transpile(code, { target: ts.ScriptTarget.ES2022 }))
    (...Object.values(bindings));
}

test('People filmstrip never retains the combined People/Folders native query', () => {
  const bindings = { computed: fn => ({ get value() { return fn(); } }),
    config: { main: { sidebarIndex: 6 }, settings: { grid: { nativeGrid: true } }, leftStack: {} },
    SIDEBAR: { PERSON: 6 }, tempViewMode: ref('none'), libConfig: { person: { id: 4419, name: 'Rad' } },
    isNamedPersonName: () => true, personFaces: { reviewMode: false, ignoredMode: false },
    isFilmstripView: ref(true), currentQuerySource: ref('query'), isPeopleAllQuery: () => true,
    isAlbumThumbnailView: ref(false), isCalendarDateSections: ref(false) };
  const api = evaluate(`${declaration('isPeopleAllView')}\n${declaration('nativeGridOn')};return {isPeopleAllView,nativeGridOn};`, bindings);
  assert.equal(api.isPeopleAllView.value, false, 'filmstrip must query the selected person alone');
  assert.equal(api.nativeGridOn.value, false, 'native section reports cannot switch filmstrip back to Folders');
});

test('switching People layouts refreshes the query and keeps a selected photo belonging to that person', async () => {
  const node = ast.statements.find(s => ts.isExpressionStatement(s) && ts.isCallExpression(s.expression)
    && s.expression.expression.getText(ast) === 'watch'
    && s.expression.arguments[0]?.getText(ast).includes('Boolean(isFilmstripView.value)'));
  assert.ok(node);
  let changed; const calls = [];
  const api = evaluate(`let pendingFocusedFileId=null;${node.getText(ast)};return ()=>pendingFocusedFileId;`, {
    watch: (_, fn) => { changed = fn; }, isFilmstripView: ref(true), isPersonView: ref(true),
    tempViewMode: ref('none'), libConfig: { person: { id: 4419, name: 'Rad' } },
    selectedItemIndex: ref(2), fileList: ref([{id:1},{id:2},{id:9,face_person_id:4419}]),
    personFaces: { people: new Map([[4419, {confirmedFaces:new Map([[9,1]]),suggestions:new Map(),ignored:new Map()}]]) },
    updateContent: (...args) => calls.push(args), stopSlideShow() {}, resetGroupingState() {},
    nextTick, gridViewRef: ref(null),
  });
  await changed(true); await nextTick();
  assert.equal(calls.length, 1, 'layout change must reload a person-scoped query');
  assert.equal(api(), 9, 'preserve photo identity, never reuse the old combined-list index');
});

test('Ignored and review changes also reload a person opened from the Info pane', async () => {
  const watchers = ast.statements.filter(s => ts.isExpressionStatement(s) && ts.isCallExpression(s.expression)
    && s.expression.expression.getText(ast) === 'watch'
    && /personFaces\.(ignoredMode|reviewMode)/.test(s.expression.arguments[0]?.getText(ast) || ''));
  const callbacks = [], calls = [];
  evaluate(watchers.map(n => n.getText(ast)).join('\n'), {
    watch: (_, fn) => callbacks.push(fn), isPersonView: ref(true), tempViewMode: ref('person'),
    personFaces: { ignoredMode: true, reviewMode: false }, libConfig: { person: { id: 4416, name: 'James' } },
    selectedItemIndex: ref(1000), scrollPosition: ref(1000),
    enterPersonTempView: (...args) => calls.push(args), updateContent: () => assert.fail('must retain temporary-view Back context'),
  });
  await callbacks[0]();
  assert.deepEqual(calls, [[4416, 'James']]);
});

test('suggestion count jumps to the first actual suggestion within that person, without filtering or changing photos', async () => {
  const jumps = [], queries = [];
  let finish;
  const loaded = new Promise(resolve => { finish = resolve; });
  const api = evaluate(`let currentContentRequestId=1;${declaration('handlePersonSuggestions')};
    return {jump:handlePersonSuggestions,cancel:()=>currentContentRequestId++};`, {
    isPeopleAllLoaded: () => true, peopleSectionOf: id => id === 4419 ? {rowIndex:1200} : null,
    whenPersonFacesLoaded: () => loaded,
    getCachedGroupFileIds: async id => {queries.push(id); return [1,3,9,2,8];},
    personFaces: {people:new Map([[4419,{suggestions:new Map([[2,20],[8,80]])}]])},
    scrollToPersonSection: (...args) => jumps.push(args),
  });
  const pending = api.jump({detail:{personId:4419}}); finish(); await pending;
  assert.deepEqual(jumps, [[4419,3]], 'jump to first suggestion, not the following person or last confirmed photo');
  const stale = api.jump({detail:{personId:4419}}); api.cancel(); await stale;
  assert.equal(jumps.length, 1, 'navigation away cancels a delayed suggestion jump');
  assert.deepEqual(queries, ['4419'], 'do not query a new view with a stale person');
  await api.jump({detail:{personId:999}});
  assert.equal(jumps.length, 1);
});

test('restoring an ignored face refreshes a temporary person and keeps its Back context', async () => {
  const calls = [];
  const handle = evaluate(`${declaration('handleFaceSuggestionsChanged')};return handleFaceSuggestionsChanged;`, {
    isPeopleAllView: ref(false), isPeopleAllLoaded: () => false,
    isPersonView: ref(true), tempViewMode: ref('person'), libConfig: {person:{id:4416,name:'James'}},
    enterPersonTempView: (...args) => calls.push(args),
  });
  await handle({detail:{personId:4416,reload:true}});
  assert.deepEqual(calls, [[4416,'James']]);
  await handle({detail:{personId:4419,reload:true}});
  assert.equal(calls.length, 1, 'another person cannot replace the active temporary view');
});

test('startup maximization keeps the web grid at Folders while the native grid repaints', async () => {
  const grid = fs.readFileSync(new URL('../src/components/GridView.vue', import.meta.url), 'utf8');
  const gridAst = ts.createSourceFile('GridView.ts', parse(grid).descriptor.scriptSetup.content,
    ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const functions = ['restoreNativeViewport', 'refreshViewportAfterResize'].map(name => {
    const node = gridAst.statements.find(s => ts.isFunctionDeclaration(s) && s.name?.text === name);
    assert.ok(node, `Missing resize handler ${name}`);
    return node.getText(gridAst);
  }).join('\n');
  assert.match(source, /:native-row-index="folderViewportRowIndex"/);
  assert.match(grid, /new ResizeObserver\(refreshViewportAfterResize\)/);
  let finishLayout;
  const layout = new Promise(resolve => { finishLayout = resolve; });
  const calls = [], nativeGridActive = ref(true);
  const props = { nativeRowIndex: 82, nativeRowOffset: 0, selectedItemIndex: 0 };
  let folderTop = 9389;
  const resize = evaluate(functions + '\nreturn refreshViewportAfterResize;', {
    props, nativeGridActive, restoringViewport: ref(false), nextTick: () => layout,
    updateLayout: () => calls.push(['layout']),
    boxAt: row => row === 82 ? { y: folderTop, height: 56 } : undefined,
    scrollToPosition: top => calls.push(['viewport', top]),
    scrollToItem: index => calls.push(['selection', index]),
  });
  const pending = resize();
  assert.deepEqual(calls, [['layout']], 'wait for geometry at the maximized width');
  folderTop = 16933;
  finishLayout(); await pending;
  assert.deepEqual(calls, [['layout'], ['viewport', 16933]], 'never reveal saved People selection zero');
  nativeGridActive.value = false; calls.length = 0;
  await resize();
  assert.deepEqual(calls, [['layout'], ['selection', 0]], 'ordinary web Library still reveals its selection');
  nativeGridActive.value = true; props.nativeRowIndex = undefined; calls.length = 0;
  await resize();
  assert.deepEqual(calls, [['layout']], 'an unpositioned native grid must not jump to the selected person');
});

test('Folders waits for layout and suppresses People reports until its initial jump settles', async () => {
  let finishLayout, finishList;
  const layout = new Promise(resolve => { finishLayout = resolve; });
  const list = new Promise(resolve => { finishList = resolve; });
  const jumps = [];
  const uiStore = { startupContentReady: false };
  const api = evaluate(`let peopleAllSession=true, folderSyncPausedUntil=0, peopleSyncPausedUntil=0;
    const currentContentRequestId=7; let startupFolderPosition=null, startupVisibleRange=null;
    ${declaration('showFoldersAllView')}
    return { show:showFoldersAllView, pauses:()=>[folderSyncPausedUntil,peopleSyncPausedUntil] };`, {
    contentTitle: ref(''), localeMsg: ref({}), pendingRestoreScrollTop: ref(null),
    performance: { now: () => 100 }, getFileList: () => list,
    personFaces: { sessionSince: 0 }, FOLDER_VIEW_SORT: 'name',
    groupedTimelineGroups: ref([{ groupId: 'C:/Photos', rowIndex: 4 }]),
    folderSections: { list: [{}] }, waitForGroupedGridLayout: () => layout,
    scrollToFolderSection: async path => { jumps.push(path); return true; },
    uiStore,
  });
  api.show('', 7);
  assert.deepEqual(api.pauses(), [Infinity, Infinity]);
  finishList();
  await new Promise(setImmediate);
  assert.deepEqual(jumps, [], 'cannot jump before the grid has measured its rows');
  assert.equal(api.pauses()[1], Infinity, 'People reports cannot change the startup destination');
  assert.equal(uiStore.startupContentReady, false);
  finishLayout();
  await new Promise(setImmediate);
  assert.deepEqual(jumps, ['C:/Photos']);
  assert.equal(api.pauses()[1], 600);
  assert.equal(uiStore.startupContentReady, true);
});

test('folder positioning waits for native query creation and native scroll before reporting ready', async () => {
  let finishShow, finishScroll;
  const calls = [];
  const shown = new Promise(resolve => { finishShow = resolve; });
  const scrolled = new Promise(resolve => { finishScroll = resolve; });
  const jump = evaluate(`let folderSyncPausedUntil = 0; ${declaration('scrollToFolderSection')}; return scrollToFolderSection;`, {
    folderSectionIn: () => ({ rowIndex: 101 }), scheduleNeighbourPrefetch() {},
    nativeGridOn: ref(true), nativeTopSection: ref(null), nativeGridReady: shown, folderViewportPosition: ref(null),
    performance: { now: () => 100 }, nativeGridScrollTo: row => { calls.push(['native', row]); return scrolled; },
    nextTick, gridViewRef: ref({ scrollToRowIndex: row => calls.push(['page', row]) }),
  });
  const pending = jump('C:/Photos');
  await new Promise(setImmediate);
  assert.deepEqual(calls, []);
  finishShow(); await new Promise(setImmediate);
  assert.deepEqual(calls, [['native', 101]]);
  finishScroll(); await pending;
  assert.deepEqual(calls, [['native', 101], ['page', 101]]);
});

test('hidden startup layout does not wait for a visible animation frame', async () => {
  const calls = [];
  const api = evaluate(`${declaration('waitForGroupedGridLayout')}
    ${declaration('waitForContentLoadingPaint')}; return {layout:waitForGroupedGridLayout,paint:waitForContentLoadingPaint};`, {
    uiStore: { startupContentReady: false }, nextTick,
    requestAnimationFrame: () => assert.fail('hidden startup must not await a visible paint'),
    gridViewRef: ref({ refreshLayout: () => calls.push('layout') }),
  });
  await api.paint(); await api.layout();
  assert.deepEqual(calls, ['layout']);
});

function rangeHarness(hydrateSelectionRange = async () => true) {
  const selectedItemIndex = ref(4), fileList = ref(Array.from({ length: 10 }, (_, i) => ({ id: i + 1 })));
  const selectMode = ref(false), selectedCount = ref(0), selectedFileIds = new Set();
  const names = ['performNavigate', 'requestNavigate', 'keyActions', 'handleLocalKeyDown', 'handleKeyDown',
    'handleLocalKeyUp', 'toggleKeyboardSelection', 'selectKeyboardRow', 'handleSelectMode',
    'clearLoadedSelectionFlags', 'resetSelectionSummary', 'setItemSelected'];
  if (source.includes('function resetKeyboardRangeForNavigation')) names.push('resetKeyboardRangeForNavigation');
  const api = evaluate(`let keyboardRowSelectionQueue=Promise.resolve(),keyboardSelectionGeneration=0;
    ${names.map(declaration).join('\n')};return {local:handleLocalKeyDown,global:handleKeyDown,up:handleLocalKeyUp};`, {
    selectedItemIndex, fileList, selectMode, selectedCount, selectedFileIds, selectedSize: ref(0),
    lastSelectedIndex: ref(4), keyboardSelectionAnchorIndex: ref(-1),
    keyboardSelectionKeepsPanelClosed: ref(false), groupSelectedCountMap: ref({}), groupSelectedSizeMap: ref({}),
    syncSelectionVersions: () => {}, mirrorSelectionToCopies: () => {},
    applySelectionDelta: (item, delta) => { selectedCount.value += delta; },
    ensureGroupedFileAtIndex: () => true, isRealFileItem: file => !!file?.id,
    hydrateSelectionRange, isScanStreamingMode: ref(false),
    config: { rightPanel: {} }, stopSlideShow: () => {},
    uiStore: { activePane: 'content', inputStack: [] }, isEditableTarget: () => false,
    isTextInputFocused: () => false, checkUnsavedChanges: fn => fn(), editHistoryAction: () => null,
    shortcutPlatform: 'windows', matchesShortcut: () => false, isMac: false,
    LIBRARY_VIEW_ACTIONS: [], getMatchedRating: () => null, getMatchedCulling: () => null,
    getMatchedViewBackground: () => null, getActivePreviewMode: () => 'none',
    handleQuickPreviewShortcut: () => false, isMapVisible: ref(false), isSlideShow: ref(false),
    isFilmstripView: ref(false), usesGeometryNavigation: ref(false), showQuickView: ref(false),
    gridViewRef: ref({ getColumnCount: () => 3, getNextItemIndex: () => -1,
      getItemRowIndices: index => Array.from({ length: Math.min(3, 10 - Math.floor(index / 3) * 3) },
        (_, i) => Math.floor(index / 3) * 3 + i) }),
  });
  return { selectedItemIndex, fileList, selectMode, selectedFileIds,
    press(key, shiftKey = false) {
      const event = { key, shiftKey, target: {}, preventDefault() {}, defaultPrevented: false };
      api.global({ payload: event }); api.local(event);
    },
    releaseShift() { api.up({ key: 'Shift' }); },
  };
}
async function settleSelection() {
  for (let i = 0; i < 8; i++) await Promise.resolve();
  await nextTick();
}

for (const [key, extended, single] of [['ArrowRight', 5, 6], ['ArrowLeft', 3, 2],
                                    ['ArrowDown', 7, 9], ['ArrowUp', 1, 0]]) {
  test(`${key} without Shift replaces the preceding Shift-selected range with one photo`, async () => {
    const h = rangeHarness();
    h.press(key, true); await settleSelection();
    assert.equal(h.selectedItemIndex.value, extended);
    assert.equal(h.selectMode.value, true);
    assert.ok(h.selectedFileIds.size > 1);
    h.releaseShift(); h.press(key); await settleSelection();
    assert.equal(h.selectedItemIndex.value, single);
    assert.equal(h.selectMode.value, false, 'plain arrow returns to one active photo');
    assert.equal(h.selectedFileIds.size, 0, 'old range is no longer actionable');
    assert.ok(h.fileList.value.every(file => !file.isSelected));
  });
}

test('a pending Shift range load cannot reapply selection after a plain arrow', async () => {
  let finish;
  const h = rangeHarness(() => new Promise(resolve => { finish = resolve; }));
  h.press('ArrowRight', true); await settleSelection();
  h.releaseShift(); h.press('ArrowRight'); await settleSelection();
  finish(true); await settleSelection();
  assert.equal(h.selectedItemIndex.value, 5);
  assert.equal(h.selectMode.value, false);
  assert.equal(h.selectedFileIds.size, 0);
  assert.ok(h.fileList.value.every(file => !file.isSelected));
});

test('a queued Shift row action cannot run after a plain arrow replaces it', async () => {
  const h = rangeHarness();
  h.press('ArrowDown', true);
  h.releaseShift(); h.press('ArrowRight');
  await settleSelection();
  assert.equal(h.selectedItemIndex.value, 5);
  assert.equal(h.selectMode.value, false);
  assert.equal(h.selectedFileIds.size, 0);
});

test('a new Shift selection starts at the photo reached by the plain arrow', async () => {
  const h = rangeHarness();
  h.press('ArrowRight', true); await settleSelection();
  h.releaseShift(); h.press('ArrowRight'); await settleSelection();
  h.press('ArrowRight', true); await settleSelection();
  assert.equal(h.selectedItemIndex.value, 7);
  assert.deepEqual([...h.selectedFileIds].sort((a, b) => a - b), [7, 8]);
});

test('actual Library event handlers route all four arrows once and leave typing/dialogs alone', () => {
  const selectedItemIndex = ref(4), fileList = ref(Array.from({ length: 10 }, (_, id) => ({ id })));
  const uiStore = { activePane: 'content', inputStack: [] };
  const bindings = {
    selectedItemIndex, fileList, uiStore, selectMode: ref(false), selectedCount: ref(0),
    isEditableTarget: target => target?.editable === true, isTextInputFocused: () => false,
    checkUnsavedChanges: fn => fn(), editHistoryAction: () => null,
    shortcutPlatform: 'windows', matchesShortcut: () => false, isMac: false,
    LIBRARY_VIEW_ACTIONS: [], getMatchedRating: () => null, getMatchedCulling: () => null,
    getMatchedViewBackground: () => null, getActivePreviewMode: () => 'none',
    handleQuickPreviewShortcut: () => false, isMapVisible: ref(false), isSlideShow: ref(false),
    isFilmstripView: ref(false), usesGeometryNavigation: ref(false),
    gridViewRef: ref({ getColumnCount: () => 3 }), showQuickView: ref(false),
    keyboardSelectionAnchorIndex: ref(-1), handleSelectMode: () => {},
  };
  const api = evaluate(`let keyboardSelectionGeneration=0;${['performNavigate', 'requestNavigate', 'keyActions', 'handleLocalKeyDown', 'handleKeyDown',
    ...(source.includes('function resetKeyboardRangeForNavigation') ? ['resetKeyboardRangeForNavigation'] : [])]
    .map(declaration).join('\n')};return {local:handleLocalKeyDown,global:handleKeyDown};`, bindings);
  const press = (key, target = {}) => {
    const event = { key, target, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; } };
    if (!target.editable) api.global({ payload: event }); // App excludes editable targets in capture.
    api.local(event);
  };
  for (const [key, expected] of [['ArrowRight', 5], ['ArrowLeft', 4], ['ArrowDown', 7], ['ArrowUp', 4]]) {
    press(key); assert.equal(selectedItemIndex.value, expected, key);
  }
  for (const key of ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']) {
    press(key, { editable: true }); assert.equal(selectedItemIndex.value, 4, 'typing keeps its own arrows');
    uiStore.inputStack = ['MessageBox']; press(key); assert.equal(selectedItemIndex.value, 4, 'dialog owns input');
    uiStore.inputStack = []; uiStore.activePane = 'left-sidebar'; press(key);
    assert.equal(selectedItemIndex.value, 4, 'sidebar owns input'); uiStore.activePane = 'content';
  }
});

test('first arrow after a native thumbnail click starts from that photo while its row loads', async () => {
  for (const [direction, expected] of [['next', 5], ['prev', 3]]) {
    const selectedItemIndex = ref(0);
    let rowReady = false, finishLoad;
    const loaded = new Promise(resolve => { finishLoad = resolve; });
    const api = evaluate(`${declaration('handleItemClicked')}\n${declaration('performNavigate')};return {handleItemClicked,performNavigate};`, {
      selectedItemIndex, fileList: ref(Array(10)), lastSelectedIndex: ref(0),
      ensureGroupedFileAtIndex: () => rowReady, loadGroupedFileAtIndex: () => loaded,
      nativeGridOn: ref(true), selectMode: ref(false), keyboardSelectionKeepsPanelClosed: ref(false),
      checkUnsavedChanges: fn => fn(),
    });
    api.handleItemClicked(4);
    api.performNavigate(direction);
    assert.equal(selectedItemIndex.value, expected);
    rowReady = true; finishLoad(true); await loaded;
    assert.equal(selectedItemIndex.value, expected, 'late row cannot reclaim selection');
  }
});

test('Library Left and Right move exactly one photo and stop at list boundaries', () => {
  const selectedItemIndex = ref(4), fileList = ref(Array.from({ length: 10 }, (_, id) => ({ id })));
  const api = evaluate(`${declaration('performNavigate')};return performNavigate;`, {
    selectedItemIndex, fileList, checkUnsavedChanges: fn => fn(),
  });
  api('next'); assert.equal(selectedItemIndex.value, 5);
  api('prev'); assert.equal(selectedItemIndex.value, 4);
  selectedItemIndex.value = 0; api('prev'); assert.equal(selectedItemIndex.value, 0);
  selectedItemIndex.value = 9; api('next'); assert.equal(selectedItemIndex.value, 9);
});

test('Library Up and Down move a row, including an incomplete final row', () => {
  const selectedItemIndex = ref(4), fileList = ref(Array.from({ length: 10 }, (_, id) => ({ id })));
  const api = evaluate(`${declaration('keyActions')};return keyActions;`, {
    selectedItemIndex, fileList, usesGeometryNavigation: ref(false),
    gridViewRef: ref({ getColumnCount: () => 3 }), getActivePreviewMode: () => 'none',
    checkUnsavedChanges: fn => fn(),
  });
  api.ArrowDown(); assert.equal(selectedItemIndex.value, 7);
  api.ArrowUp(); assert.equal(selectedItemIndex.value, 4);
  selectedItemIndex.value = 8; api.ArrowDown(); assert.equal(selectedItemIndex.value, 9);
  selectedItemIndex.value = 1; api.ArrowUp(); assert.equal(selectedItemIndex.value, 0);
});

test('grouped Library Up and Down use photo geometry and do not select headers', () => {
  const selectedItemIndex = ref(2), calls = [];
  const api = evaluate(`${declaration('keyActions')};return keyActions;`, {
    selectedItemIndex, fileList: ref(Array(8)), usesGeometryNavigation: ref(true),
    gridViewRef: ref({ getNextItemIndex: (index, direction) => {
      calls.push([index, direction]); return direction === 'down' ? 6 : 2;
    } }), getActivePreviewMode: () => 'none', checkUnsavedChanges: fn => fn(),
  });
  api.ArrowDown(); assert.equal(selectedItemIndex.value, 6);
  api.ArrowUp(); assert.equal(selectedItemIndex.value, 2);
  assert.deepEqual(calls, [[2, 'down'], [6, 'up']]);
});

test('keyboard selection reaches the native frame, including after the native view is shown', async () => {
  const scope = effectScope(), calls = [], visibility = [], selectedItemIndex = ref(2), nativeGridOn = ref(true);
  let finishShow;
  try {
    const api = scope.run(() => evaluate(`
      let nativeGridShown, nativeGridReady;
      ${declaration('syncNativeGridSelection')}
      ${declaration('showNativeGrid')}
      ${source.match(/watch\(selectedItemIndex, syncNativeGridSelection\);/)[0]}
      return {showNativeGrid};`, {
      selectedItemIndex, nativeGridOn, watch, gridSize: ref(90),
      window: { devicePixelRatio: 1 }, config: { settings: { thumbnailSize: 256 } },
      nativeGridSelect: (index, ensureVisible) => { calls.push(index); visibility.push(ensureVisible); },
      nativeGridShow: () => new Promise(resolve => { finishShow = resolve; }),
    }));
    api.showNativeGrid({}, 'fixture');
    finishShow(); await Promise.resolve(); assert.deepEqual(calls, [2]);
    assert.deepEqual(visibility, [false], 'frame synchronization must not scroll back to an offscreen People photo');
    for (const index of [3, 2, 6, 2, -1]) {
      selectedItemIndex.value = index; await nextTick();
      assert.equal(calls.at(-1), index);
    }
    nativeGridOn.value = false;
    selectedItemIndex.value = 4; await nextTick(); assert.equal(calls.at(-1), -1);
  } finally { scope.stop(); }
});
