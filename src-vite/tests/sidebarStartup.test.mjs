import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';
import { ref, computed, nextTick } from 'vue';

const source = fs.readFileSync(process.env.LAPCASA_SIDEBAR_SOURCE
  || new URL('../src/components/LeftPaneStack.vue', import.meta.url), 'utf8');
const { descriptor } = parse(source);
const SIDEBAR = { SMART_ALBUM: 2, PERSON: 6, ALBUM: 1 };
function sidebar(index = SIDEBAR.ALBUM, height = 500) {
  let mount, resize;
  const events = [];
  const config = { main: { sidebarIndex: index }, leftStack: {
    albumsCollapsed: false, peopleCollapsed: false, foldersCollapsed: false,
  } };
  const libConfig = { activePane: 'main' };
  const script = descriptor.scriptSetup.content.replace(/^import .*$/gm, '');
  const bindings = { ref, computed, nextTick, config, libConfig, SIDEBAR,
    useI18n: () => ({ locale: ref('en'), messages: ref({ en: { sidebar: {} } }) }),
    onMounted: callback => { mount = callback; }, onBeforeUnmount() {},
    defineEmits: () => (name, value) => events.push([name, value]), defineExpose() {},
    ResizeObserver: class { constructor(callback) { resize = callback; } observe() {} disconnect() {} },
  };
  const api = new Function(...Object.keys(bindings), ts.transpile(script + `
    return {scrollerRef, albumsRef, peopleRef, foldersRef, albumListRef,
      cancel:typeof cancelInitialFolderReveal==='function'?cancelInitialFolderReveal:()=>{}};`,
    { target: ts.ScriptTarget.ES2022 }))(...Object.values(bindings));
  const scroller = { scrollTop: 0, clientHeight: height };
  api.scrollerRef.value = scroller;
  api.albumsRef.value = { offsetTop: 0, offsetHeight: 100 };
  api.peopleRef.value = { offsetTop: 100, offsetHeight: 1200 };
  api.foldersRef.value = { offsetTop: 1300, offsetHeight: 1800 };
  api.albumListRef.value = { revealSelectedFolder() {} };
  return { api, config, libConfig, scroller, events, mount: () => mount(), resize: () => resize() };
}

test('Folders startup scrolls the left column to Folders and highlights its rail icon', async () => {
  const a = sidebar();
  a.mount();
  await nextTick();
  assert.equal(a.scroller.scrollTop, 1300);
  assert.deepEqual(a.events.at(-1), ['section-in-view', SIDEBAR.ALBUM]);
});

test('late People layout cannot leave the Folders sidebar scrolled inside People', async () => {
  const a = sidebar();
  a.mount();
  await nextTick();
  a.api.peopleRef.value.offsetHeight += 900;
  a.api.foldersRef.value.offsetTop += 900;
  a.resize();
  await nextTick();
  assert.equal(a.scroller.scrollTop, 2200);
  assert.deepEqual(a.events.at(-1), ['section-in-view', SIDEBAR.ALBUM]);
});

test('Folders remains highlighted when the whole sidebar fits and cannot scroll', async () => {
  const a = sidebar();
  Object.defineProperty(a.scroller, 'scrollTop', { get: () => 0, set() {} });
  a.mount();
  await nextTick();
  a.resize();
  await nextTick();
  assert.deepEqual(a.events.at(-1), ['section-in-view', SIDEBAR.ALBUM]);
});

test('manual sidebar navigation stops startup anchoring and keeps normal section tracking', async () => {
  const a = sidebar();
  a.mount();
  await nextTick();
  a.api.cancel();
  a.scroller.scrollTop = 200;
  a.resize();
  await nextTick();
  assert.equal(a.scroller.scrollTop, 200);
  assert.deepEqual(a.events.at(-1), ['section-in-view', SIDEBAR.PERSON]);
});

test('switching to People or a collection cancels the initial Folders jump', async () => {
  for (const collection of [false, true]) {
    const a = sidebar();
    a.mount();
    await nextTick();
    if (collection) a.libConfig.activePane = 'collection';
    else a.config.main.sidebarIndex = SIDEBAR.PERSON;
    a.scroller.scrollTop = 200;
    a.resize();
    await nextTick();
    assert.equal(a.scroller.scrollTop, 200);
  }
});

test('People pagination only runs while its list end overlaps or approaches the sidebar viewport', () => {
  const person = parse(fs.readFileSync(new URL('../src/components/Person.vue', import.meta.url), 'utf8')).descriptor;
  const ast = ts.createSourceFile('Person.ts', person.scriptSetup.content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const handler = ast.statements.find(s => ts.isFunctionDeclaration(s) && s.name.text === 'handleStackedScroll').getText(ast);
  for (const [bottom, expected] of [[99, 0], [100, 0], [150, 1], [750, 1], [801, 0]]) {
    let loads = 0;
    const bindings = { props: { collapsed: false, scroller: { getBoundingClientRect: () => ({ top: 100, bottom: 600 }) } },
      personListRef: ref({ getBoundingClientRect: () => ({ bottom }) }), hasMorePersons: ref(true),
      isUnnamedSectionCollapsed: ref(false), unnamedPersons: ref([]), loadPersons: () => { loads++; } };
    new Function(...Object.keys(bindings), ts.transpile(handler + ';handleStackedScroll();'))(...Object.values(bindings));
    assert.equal(loads, expected, `People list end at ${bottom}`);
  }
});

test('sidebar component compiles and user wheel, pointer and keyboard input release startup anchoring', () => {
  const script = compileScript(descriptor, { id: 'LeftPaneStack.vue' });
  const template = compileTemplate({ source: descriptor.template.content, filename: 'LeftPaneStack.vue',
    id: 'LeftPaneStack.vue', compilerOptions: { bindingMetadata: script.bindings } });
  assert.deepEqual(template.errors, []);
  for (const event of ['wheel.passive', 'pointerdown.capture', 'keydown.capture']) {
    assert.ok(descriptor.template.content.includes(`@${event}="cancelInitialFolderReveal"`));
  }
});
