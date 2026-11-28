// Exercise the production sidebar hierarchy and keyboard handlers without disk scans.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';
import { ref } from 'vue';

const moduleText = fs.readFileSync(new URL('../src/common/folderDisplay.ts', import.meta.url), 'utf8');
const js = ts.transpile(moduleText.replace(/export /g, ''), { target: ts.ScriptTarget.ES2022 });
const { hierarchy, visible } = new Function(js + ';return {hierarchy:folderDisplayHierarchy,visible:visibleFolderDisplayRows};')();
const folder = (id, path, album_id = 1, is_favorite = false) => ({
  id, path, album_id, name: path.split(/[\\/]/).pop(), is_favorite, count: id, has_subfolders: false,
});
const folders = [folder(1, 'C:/Photos'), folder(2, 'C:/Photos/Trips'), folder(3, 'C:/Photos/Trips/Beach', 1, true),
  folder(4, 'C:/Photos/Trips2'), folder(5, 'C:/Photos/Trips2/Other'), folder(6, 'C:/Other/Trips', 2)];
const roots = { 1: 'C:/Photos', 2: 'C:/Other' };
const tree = hierarchy(folders, roots);
const ids = rows => rows.map(row => row.folder.id);

test('keeps the current folder population/order/counts, with real path-boundary parents', () => {
  assert.deepEqual(ids(tree), [1, 2, 3, 4, 5, 6]);
  assert.deepEqual(tree.map(row => row.depth), [0, 1, 2, 1, 2, 1]);
  assert.deepEqual(tree.map(row => row.parentKey), [null, tree[0].key, tree[1].key, tree[0].key, tree[3].key, null]);
  assert.deepEqual(tree.map(row => row.hasChildren), [true, true, false, true, false, false]);
  assert.deepEqual(tree.map(row => row.folder.count), folders.map(row => row.count));
  assert.ok(folders.every(row => row.has_subfolders === false), 'do not mutate source metadata');
});

test('both presentations share collapse state; collapsing Trips cannot hide Trips2', () => {
  assert.deepEqual(ids(visible(tree, [])), [1, 2, 3, 4, 5, 6]);
  assert.deepEqual(ids(visible(tree, [tree[1].key])), [1, 2, 4, 5, 6]);
  assert.deepEqual(ids(visible(tree, [tree[0].key, tree[1].key])), [1, 6]);
  assert.deepEqual(ids(visible(tree, [tree[1].key])), [1, 2, 4, 5, 6], 'inner fold survives reopening its parent');
});

test('a missing photo-free intermediate folder does not prevent collapsing its descendants', () => {
  const rows = hierarchy([folder(1, 'C:\\Photos'), folder(2, 'C:\\Photos\\Empty\\Child')], { 1: 'C:/Photos' });
  assert.equal(rows[1].parentKey, rows[0].key);
  assert.equal(rows[1].depth, 2);
  assert.deepEqual(ids(visible(rows, [rows[0].key])), [1]);
});

test('search and favorites reveal matching descendants and context without destroying saved folds', () => {
  const collapsed = [tree[0].key, tree[1].key];
  assert.deepEqual(ids(visible(tree, collapsed, 'Beach')), [1, 2, 3]);
  assert.deepEqual(ids(visible(tree, collapsed, 'C:\\Photos\\Trips\\Beach')), [1, 2, 3]);
  assert.deepEqual(ids(visible(tree, collapsed, '', true)), [1, 2, 3]);
  assert.deepEqual(ids(visible(tree, collapsed, 'not present')), []);
  assert.deepEqual(ids(visible(tree, collapsed)), [1, 6]);
  assert.deepEqual(collapsed, [tree[0].key, tree[1].key]);
});

const component = fs.readFileSync(new URL('../src/components/FlatFolderList.vue', import.meta.url), 'utf8');
const ast = ts.createSourceFile('FlatFolderList.ts', parse(component).descriptor.scriptSetup.content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const functions = ['toggleBranch', 'onKeyDown', 'revealSelectedBranch'].map(name => {
  const node = ast.statements.find(s => ts.isFunctionDeclaration(s) && s.name?.text === name);
  assert.ok(node); return node.getText(ast);
}).join('\n');
function navigation(selectedPath = folders[1].path) {
  const libConfig = { album: { collapsedFolderKeys: [], position: { folderPath: selectedPath, fileId: 99, within: 0.4 } } };
  const selected = ref(selectedPath), chosen = [];
  const selection = { selectFolder: (album, folder) => { chosen.push(folder.path); selected.value = folder.path; } };
  const target = {}, filtering = { value: false };
  const collapsedKeys = { get value() { return libConfig.album.collapsedFolderKeys; } };
  const rows = { get value() { return visible(tree, collapsedKeys.value); } };
  const api = new Function('libConfig', 'collapsedKeys', 'filtering', 'rows', 'hierarchy', 'selection', 'isSelectedPath',
    'isEditableTarget', 'uiStore', 'document', 'scrollRef',
    ts.transpile(functions, { target: ts.ScriptTarget.ES2022 }) + ';return {onKeyDown,toggleBranch,revealSelectedBranch};')(
      libConfig, collapsedKeys, filtering, rows, { value: tree }, selection, path => selected.value === path,
      () => false, { inputStack: [], activePane: 'left-sidebar' }, { activeElement: target }, { value: target });
  const key = name => api.onKeyDown({ key: name, preventDefault() {} });
  return { ...api, key, libConfig, selected, chosen, rows, filtering };
}

test('Left/Right collapse and expand without changing selection or the photo cursor, then navigate parent/child', () => {
  const n = navigation(); const position = structuredClone(n.libConfig.album.position);
  n.key('ArrowLeft'); assert.deepEqual(ids(n.rows.value), [1, 2, 4, 5, 6]);
  n.key('ArrowRight'); assert.deepEqual(ids(n.rows.value), [1, 2, 3, 4, 5, 6]);
  assert.deepEqual(n.chosen, []); assert.deepEqual(n.libConfig.album.position, position);
  n.key('ArrowRight'); assert.equal(n.selected.value, folders[2].path);
  n.key('ArrowLeft'); assert.equal(n.selected.value, folders[1].path);
  n.key('ArrowDown'); assert.equal(n.selected.value, folders[2].path);
  n.key('Home'); assert.equal(n.selected.value, folders[0].path);
  n.key('End'); assert.equal(n.selected.value, folders[5].path);
});

test('collapsing a selected descendant preserves its photos; external folder navigation can reveal its ancestors', () => {
  const n = navigation(folders[2].path);
  const position = structuredClone(n.libConfig.album.position);
  n.toggleBranch(tree[0]);
  assert.equal(n.selected.value, folders[2].path); assert.deepEqual(n.chosen, []);
  assert.deepEqual(n.libConfig.album.position, position);
  n.revealSelectedBranch(); assert.deepEqual(n.libConfig.album.collapsedFolderKeys, []);
  n.filtering.value = true; n.toggleBranch(tree[0]);
  assert.deepEqual(n.libConfig.album.collapsedFolderKeys, []);
});

test('sidebar rows stay virtualised with large metadata lists', () => {
  const many = [folder(1, 'C:/Photos'), ...Array.from({ length: 10000 }, (_, i) => folder(i + 2, `C:/Photos/F${i}`))];
  const rows = hierarchy(many, roots);
  assert.equal(visible(rows, []).length, 10001);
  assert.equal(visible(rows, [rows[0].key]).length, 1);
});

test('approved menu and both row presentations compile', () => {
  for (const name of ['FlatFolderList', 'AlbumFolder', 'TopMenuBar', 'LeftPaneStack']) {
    const file = fs.readFileSync(new URL(`../src/components/${name}.vue`, import.meta.url), 'utf8');
    const { descriptor, errors } = parse(file);
    assert.deepEqual(errors, []);
    const script = compileScript(descriptor, { id: name });
    const template = compileTemplate({ source: descriptor.template.content, filename: name + '.vue', id: name,
      compilerOptions: { bindingMetadata: script.bindings } });
    assert.deepEqual(template.errors, []);
  }
});
