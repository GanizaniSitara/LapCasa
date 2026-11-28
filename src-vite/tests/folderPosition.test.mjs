// Exercise the production Folders cursor, including close-time flushing and query isolation.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';
import { ref, computed } from 'vue';

const source = fs.readFileSync(new URL('../src/components/Content.vue', import.meta.url), 'utf8');
const ast = ts.createSourceFile('Content.ts', parse(source).descriptor.scriptSetup.content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
function declaration(name, tree = ast) {
  const node = tree.statements.find(s => ts.isFunctionDeclaration(s) && s.name?.text === name);
  assert.ok(node, `Missing production function ${name}`);
  return node.getText(tree);
}
function evaluate(code, bindings = {}) {
  return new Function(...Object.keys(bindings), ts.transpile(code, { target: ts.ScriptTarget.ES2022 }))(...Object.values(bindings));
}
const normalize = evaluate(declaration('normalizeFolderPosition') + ';return normalizeFolderPosition;');
const resolve = evaluate(declaration('resolveFolderPosition') + ';return resolveFolderPosition;', { normalizeFolderPosition: normalize });

test('Folders resumes the same photo after insertions or reordering, and clamps a deleted photo', () => {
  const saved = { folderPath: 'C:/Photos', fileId: 30, selectedFileId: null, itemIndex: 2, within: 0.35 };
  assert.deepEqual(resolve(saved, [50, 30, 10, 20]), { ...saved, itemIndex: 1 });
  assert.deepEqual(resolve(saved, [10, 20]), { ...saved, fileId: 20, itemIndex: 1 });
  assert.deepEqual(resolve(saved, []), { ...saved, fileId: null, itemIndex: null, within: 0 });
  assert.equal(normalize(null), null);
  assert.equal(normalize({ folderPath: '123' }), null, 'People sections cannot become a Folders cursor');
  assert.deepEqual(resolve({ folderPath: 'C:/Photos', itemIndex: null, within: 0.5 }, [10]),
    { folderPath: 'C:/Photos', fileId: null, selectedFileId: null, itemIndex: null, within: 0.5 });
});

test('the temporary startup anchor only applies to the main Folders view', () => {
  const node = ast.statements.find(s => ts.isVariableStatement(s)
    && s.declarationList.declarations.some(d => d.name.getText(ast) === 'activeFolderViewportPosition'));
  assert.ok(node);
  const config = { main: { sidebarIndex: 1 } }, libConfig = { activePane: 'main' };
  const position = ref({ folderPath: 'C:/Photos', fileId: 30, itemIndex: 2, within: 0.35 });
  // Evaluate each view afresh so this test does not rely on mock objects being reactive.
  const active = () => evaluate(node.getText(ast) + ';return activeFolderViewportPosition.value;', {
    config, libConfig, computed, SIDEBAR: { ALBUM: 1 }, folderViewportPosition: position,
  });
  assert.deepEqual(active(), position.value);
  config.main.sidebarIndex = 3; assert.equal(active(), null);
  config.main.sidebarIndex = 6; assert.equal(active(), null);
  config.main.sidebarIndex = 1; libConfig.activePane = 'collection'; assert.equal(active(), null);
  assert.equal(position.value.fileId, 30, 'leaving the view must not destroy its stored position');
});

function cursor({ lookup = async () => ({ rows: [{ groupId: 'C:/Photos', file: { id: 555 } }] }) } = {}) {
  const config = { main: { sidebarIndex: 1 } }, uiStore = { startupContentReady: true };
  const selectedItemIndex = ref(-1), fileList = ref([]);
  const libConfig = { activePane: 'main', _libraryId: 'A', album: { folderPath: 'C:/Photos', position: null } };
  const calls = [], timers = [];
  const api = evaluate(`let pendingFolderPosition=null, folderPositionTimer=null, folderPositionFlush=null;
    ${declaration('rememberFolderPosition')}
    ${declaration('flushFolderPosition')}
    return {remember:rememberFolderPosition,flush:flushFolderPosition};`, {
    config, uiStore, libConfig, SIDEBAR: { ALBUM: 1 }, normalizeFolderPosition: normalize,
    selectedItemIndex, fileList, getGroupedRowIndexForFileIndex: index => index < 0 ? -1 : index + 11,
    isFoldersAllQuery: () => true, groupedTimelineGroups: ref([{ groupId: 'C:/Photos', rowIndex: 10, count: 100 }]),
    getGroupingQueryParams: () => ({ foldersAll: true, peopleAll: true }),
    setTimeout: fn => { timers.push(fn); return timers.length; }, clearTimeout() {}, console,
    getGroupedQueryRows: (...args) => { calls.push(args); return lookup(...args); },
  });
  return { ...api, config, uiStore, libConfig, calls, timers, selectedItemIndex, fileList };
}

test('close-time flushing saves an unfetched photo before the debounce timer, even after visiting Search', async () => {
  const c = cursor();
  c.remember({ folderPath: 'C:/Photos', itemIndex: 45, within: 0.25 });
  assert.equal(c.libConfig.album.position, null, 'wheel animation does not write configuration every frame');
  c.config.main.sidebarIndex = 3;
  await c.flush();
  assert.deepEqual(c.calls, [[{ foldersAll: true, peopleAll: true }, 56, 1]], 'resolve against captured Folders query');
  assert.deepEqual(c.libConfig.album.position, { folderPath: 'C:/Photos', fileId: 555, selectedFileId: null, itemIndex: 45, within: 0.25 });
});

test('People, Search, collections and unfinished startup cannot replace the saved Folders position', async () => {
  const c = cursor();
  const saved = { folderPath: 'C:/Photos', fileId: 555, selectedFileId: null, itemIndex: 45, within: 0.25 };
  c.remember(saved); await c.flush();
  for (const sidebar of [6, 3]) {
    c.config.main.sidebarIndex = sidebar;
    c.remember({ ...saved, itemIndex: 0 }); await c.flush();
    assert.deepEqual(c.libConfig.album.position, saved);
  }
  c.config.main.sidebarIndex = 1; c.libConfig.activePane = 'collection';
  c.remember({ ...saved, itemIndex: 0 }); await c.flush();
  assert.deepEqual(c.libConfig.album.position, saved);
  c.libConfig.activePane = 'main'; c.uiStore.startupContentReady = false;
  c.remember({ ...saved, itemIndex: 0 }); await c.flush();
  assert.deepEqual(c.libConfig.album.position, saved);
});

test('a pending cursor cannot be saved into a different library', async () => {
  const c = cursor();
  c.remember({ folderPath: 'C:/Photos', itemIndex: 45, within: 0.25 });
  c.libConfig._libraryId = 'B';
  await c.flush();
  assert.equal(c.libConfig.album.position, null);
  assert.deepEqual(c.calls, []);
});

test('an older metadata lookup cannot overwrite a newer scroll position', async () => {
  let finish;
  const c = cursor({ lookup: () => new Promise(resolve => { finish = resolve; }) });
  c.remember({ folderPath: 'C:/Photos', itemIndex: 45, within: 0.25 });
  const old = c.flush();
  const newest = { folderPath: 'C:/Photos', fileId: 999, selectedFileId: null, itemIndex: 80, within: 0.6 };
  c.remember(newest);
  finish({ rows: [{ group_id: 'C:/Photos', file: { id: 555 } }] });
  await old;
  assert.deepEqual(c.libConfig.album.position, newest);
  await c.flush();
  assert.deepEqual(c.libConfig.album.position, newest);
});

test('closing waits for a metadata lookup that the idle timer already started', async () => {
  let finish;
  const c = cursor({ lookup: () => new Promise(resolve => { finish = resolve; }) });
  c.remember({ folderPath: 'C:/Photos', itemIndex: 45, within: 0.25 });
  const saving = c.flush();
  let closed = false;
  const closing = c.flush().then(() => { closed = true; });
  await Promise.resolve();
  assert.equal(closed, false);
  finish({ rows: [{ group_id: 'C:/Photos', file: { id: 555 } }] });
  await Promise.all([saving, closing]);
  assert.equal(closed, true);
  assert.equal(c.libConfig.album.position.fileId, 555);
});

test('the Folders selection is captured separately from later People or Search selection', async () => {
  const c = cursor();
  c.selectedItemIndex.value = 50;
  c.fileList.value[50] = { id: 777 };
  c.remember({ folderPath: 'C:/Photos', fileId: 555, itemIndex: 45, within: 0.25 });
  c.config.main.sidebarIndex = 3;
  c.fileList.value[50] = { id: 999 };
  await c.flush();
  assert.equal(c.libConfig.album.position.selectedFileId, 777);
});

test('web viewport anchor is the first photo in its visible row, with the row offset', () => {
  const grid = fs.readFileSync(new URL('../src/components/GridView.vue', import.meta.url), 'utf8');
  const tree = ts.createSourceFile('GridView.ts', parse(grid).descriptor.scriptSetup.content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const boxes = [{ y: 0, height: 56 }, ...Array.from({ length: 15 }, (_, i) => ({ y: 56 + Math.floor(i / 5) * 100, height: 100 }))];
  const anchor = evaluate(declaration('getViewportAnchor', tree) + ';return getViewportAnchor;', {
    getScrollTop: () => 181, renderItems: ref(boxes), boxAt: i => boxes[i],
  });
  assert.deepEqual(anchor(), { rowIndex: 6, within: 0.25 });
});

test('both changed grid components compile with the restored viewport properties', () => {
  for (const name of ['Content', 'GridView']) {
    const file = fs.readFileSync(new URL(`../src/components/${name}.vue`, import.meta.url), 'utf8');
    const { descriptor, errors } = parse(file);
    assert.deepEqual(errors, []);
    const script = compileScript(descriptor, { id: name });
    const template = compileTemplate({ source: descriptor.template.content, filename: name + '.vue', id: name,
      compilerOptions: { bindingMetadata: script.bindings } });
    assert.deepEqual(template.errors, []);
  }
});
