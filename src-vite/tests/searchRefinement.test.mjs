import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import ts from 'typescript';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';

const filterSource = fs.readFileSync(new URL('../src/common/searchFilters.ts', import.meta.url), 'utf8');
const filterScript = ts.transpileModule(filterSource, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } }).outputText.replace(/^export /gm, '');
const filterContext = vm.createContext({});
vm.runInContext(filterScript + '\nglobalThis.normalize = normalizeSearchFilters;', filterContext);

test('structured UI filters normalize to CLI fields without treating words as filters', () => {
  const value = filterContext.normalize([
    { type: 'raw', value: 'beach sunset' }, { type: 'person', value: 'Alice' },
    { type: 'text', value: 'New York' }, { type: 'scope', value: 'scene' },
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(value)), [['person', 'Alice'], ['ocr', 'New York'], ['match', 'scene']]);
  assert.equal(filterContext.normalize([{ type: 'ids', value: '' }]), null, 'legacy ID selections must never broaden to all photos');
});

function searchBox(invoke = async () => ({ scene: 2 })) {
  const source = fs.readFileSync(new URL('../src/components/SearchBox.vue', import.meta.url), 'utf8');
  const { descriptor } = parse(source);
  const events = [];
  const watchers = [];
  const context = vm.createContext({
    ref: value => ({ value }), computed: getter => ({ get value() { return getter(); } }),
    watch: (sources, callback) => watchers.push(callback), onMounted() {}, onUnmounted() {},
    nextTick() {}, getCurrentInstance: () => ({ uid: 1 }),
    defineProps: () => ({ modelValue: 'beach sunset', initialTokens: [], alwaysExpanded: true }),
    defineEmits: () => (event, value) => events.push([event, JSON.parse(JSON.stringify(value))]),
    defineExpose() {}, useUIStore: () => ({ removeInputHandler() {}, pushInputHandler() {} }),
    normalizeSearchFilters: filterContext.normalize,
    submitPlainSearch() {}, cancelPlainSearch() {}, config: { search: { fileType: 0 } },
    setTimeout, clearTimeout, invoke,
  });
  const script = ts.transpileModule(descriptor.scriptSetup.content, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext },
  }).outputText.replace(/^import .*$/gm, '').replace(/^export \{\};?$/gm, '');
  vm.runInContext(script + '\nglobalThis.api = {selectFacet, removeToken, emitSearchTokens, inputValue, tokens, facetOptions, categoryCounts, handleSearchSubmit};', context);
  return { ...context.api, events, watchers };
}

test('choosing a category keeps the words in a removable filter and leaves input ready for refinement', () => {
  const box = searchBox();
  box.selectFacet({ type: 'scene', value: 'beach sunset' });
  assert.equal(box.inputValue.value, '');
  assert.deepEqual(box.events.find(([event]) => event === 'search')[1], [
    { type: 'scene', value: 'beach sunset' },
  ]);
  box.removeToken(0);
  assert.deepEqual(box.events.filter(([event]) => event === 'search').at(-1)[1], []);
});

test('selected values stay fixed as filters while new words refine the query', () => {
  const box = searchBox();
  box.selectFacet({ type: 'scene', value: 'beach' });
  box.selectFacet({ type: 'person', value: 'Alice' });
  box.selectFacet({ type: 'scene', value: 'beach' });
  assert.equal(box.tokens.value.length, 2);
  box.inputValue.value = 'mountain';
  box.emitSearchTokens();
  assert.deepEqual(box.events.filter(([event]) => event === 'search').at(-1)[1], [
    { type: 'scene', value: 'beach' }, { type: 'person', value: 'Alice' },
    { type: 'raw', value: 'mountain' },
  ]);
});

test('colon text uses the same ordinary submit path, not a hidden scene grammar', () => {
  const box = searchBox();
  box.inputValue.value = 'scene: beach';
  box.handleSearchSubmit();
  assert.deepEqual(box.events.find(([event]) => event === 'search')[1], [
    { type: 'raw', value: 'scene: beach' },
  ]);
});

test('search everything removes source refinements without losing query text', () => {
  const box = searchBox();
  box.selectFacet({ type: 'scene', value: 'beach' });
  box.inputValue.value = 'beach sunset';
  box.selectFacet({ type: 'all' });
  assert.equal(box.inputValue.value, 'beach sunset');
  assert.deepEqual(box.events.filter(([event]) => event === 'search').at(-1)[1], [
    { type: 'raw', value: 'beach sunset' },
  ]);
});

test('late counts cannot overwrite counts for a newer query', async () => {
  const pending = [];
  const box = searchBox((command, args) => new Promise(resolve => pending.push({ command, args, resolve })));
  box.watchers[0]();
  await new Promise(resolve => setTimeout(resolve, 280));
  box.inputValue.value = 'mountain';
  box.watchers[0]();
  pending[0].resolve({ scene: 99 });
  await new Promise(resolve => setTimeout(resolve, 280));
  assert.equal(box.categoryCounts.value, null);
  assert.equal(pending[1].args.query, 'mountain');
  pending[1].resolve({ scene: 3 });
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(box.categoryCounts.value.scene, 3);
});

const reasonSource = fs.readFileSync(new URL('../src/common/searchMatchReasons.ts', import.meta.url), 'utf8');
const reasonScript = ts.transpileModule(reasonSource, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } }).outputText.replace(/^export /gm, '');
const reasonContext = vm.createContext({});
vm.runInContext(reasonScript + '\nglobalThis.api = {attachSearchReasons, partitionTextMatches};', reasonContext);
test('camera-only text matches are separate without changing photo/group index membership', () => {
  const { attachSearchReasons, partitionTextMatches } = reasonContext.api;
  const camera = attachSearchReasons({id: 169}, [{source:'camera',field:'Camera make',value:'Sony Ericsson'}], true);
  const person = attachSearchReasons({id: 2}, [{source:'person',field:'Person',value:'Eric'}]);
  const groups = partitionTextMatches([camera, person]);
  assert.deepEqual(JSON.parse(JSON.stringify(groups.ordered.map(file => file.id))), [2,169]);
  assert.equal(groups.camera[0].search_match_label,'Camera make: Sony Ericsson');
  assert.equal(groups.text[0].search_match_label,'Person: Eric');
  assert.equal(camera.id,169, 'ordering must never swap a photo for another group');
});

test('thumbnail errors retry the same URL twice with increasing delays', () => {
  const source = fs.readFileSync(new URL('../src/components/Thumbnail.vue', import.meta.url), 'utf8');
  const retry = source.match(/function retryThumbnail\(event: Event\) \{[\s\S]*?\n\}/)[0];
  const url = 'http://lap.localhost/library/123?ov=3';
  const image = { isConnected: true, src: '' };
  const timers = [];
  const context = vm.createContext({
    faceSrc: { value: '' }, thumbnailSrc: { value: url }, isThumbnailLoaded: { value: false },
    setTimeout: (callback, delay) => (timers.push({ callback, delay }), timers.length),
  });
  vm.runInContext('let thumbnailRetryCount = 0, thumbnailRetryTimer;\n' +
    ts.transpileModule(retry, { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText, context);
  context.retryThumbnail({ currentTarget: image });
  context.retryThumbnail({ currentTarget: image });
  assert.equal(timers.length, 1);
  timers[0].callback();
  assert.equal(image.src, url);
  context.retryThumbnail({ currentTarget: image });
  image.src = '';
  context.thumbnailSrc.value = url + '-next';
  timers[1].callback();
  assert.equal(image.src, '');
  context.retryThumbnail({ currentTarget: image });
  assert.deepEqual(timers.map(timer => timer.delay), [250, 500]);
});

for (const filename of ['SearchBox.vue', 'ImageSearch.vue', 'Content.vue', 'Thumbnail.vue']) {
  test(`${filename} compiles as a Vue component`, () => {
    const source = fs.readFileSync(new URL(`../src/components/${filename}`, import.meta.url), 'utf8');
    const { descriptor, errors } = parse(source);
    assert.deepEqual(errors, []);
    const script = compileScript(descriptor, { id: filename });
    const result = compileTemplate({ source: descriptor.template.content, filename, id: filename,
      compilerOptions: { bindingMetadata: script.bindings } });
    assert.deepEqual(result.errors, []);
  });
}
