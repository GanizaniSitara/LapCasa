// Exercise the production single-catalogue dialogs and folder-removal handler.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { ref } from 'vue';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';

const read = name => fs.readFileSync(new URL(`../src/${name}`, import.meta.url), 'utf8');
function handler(file, name, context) {
  const source = parse(read(file)).descriptor.scriptSetup.content;
  const ast = ts.createSourceFile(file + '.ts', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const node = ast.statements.find(s => ts.isVariableStatement(s) && s.declarationList.declarations.some(d => d.name.getText(ast) === name));
  assert.ok(node, name);
  return new Function(...Object.keys(context), ts.transpile(node.getText(ast), { target: ts.ScriptTarget.ES2022 }) + `;return ${name};`)(...Object.values(context));
}

test('backup targets the current catalogue without a library picker and handles cancellation', async () => {
  const calls = [], isProcessing = ref(false);
  let destination = null;
  const run = handler('components/BackupDialog.vue', 'doBackup', { isProcessing, t: x => x,
    save: async () => destination, backupCatalogue: async (...args) => { calls.push(args); return { filePath:destination,fileSize:99 }; },
    formatFileSize: n => n, toast: { success() {},error(e) { throw Error(e); } }, emit: event => calls.push(event) });
  await run(); assert.deepEqual(calls, []); assert.equal(isProcessing.value, false);
  destination = 'C:/Backups/photos.zip'; await run();
  assert.deepEqual(calls, [[destination], 'done']); assert.equal(isProcessing.value, false);
});

test('restore selects a single old backup automatically but requires a choice for a multi-catalogue backup', async () => {
  const parsed = ref(null), backupPath = ref(''), backupFileName = ref(''), selectedName = ref('');
  let entries = [{name:'Photos',dbSize:123}];
  const run = handler('components/RestoreDialog.vue', 'selectFile', { parsed, backupPath, backupFileName, selectedName,
    t: x => x, open: async () => 'C:/Backups/old.zip', parseBackupFile: async () => ({libraries:entries}), toast: {error(e) { throw Error(e); }} });
  await run(); assert.equal(selectedName.value, 'Photos'); assert.equal(backupFileName.value, 'old.zip');
  entries = [...entries,{name:'Work',dbSize:456}]; await run(); assert.equal(selectedName.value, '');
});

test('restore stages exactly one chosen snapshot and cannot report preparation after failure', async () => {
  const selectedName = ref(''), isProcessing = ref(false), prepared = ref(false), showConfirmation = ref(true), errors = [], calls = [];
  let fail = false;
  const run = handler('components/RestoreDialog.vue', 'doRestore', { selectedName, isProcessing, prepared, showConfirmation,
    backupPath:ref('C:/Backups/old.zip'), restoreCatalogue: async (...args) => {calls.push(args);if(fail)throw Error('disk full');}, toast:{error:e=>errors.push(e)} });
  await run(); assert.deepEqual(calls, []);
  selectedName.value='Work'; fail=true; await run(); assert.equal(prepared.value,false); assert.equal(isProcessing.value,false); assert.deepEqual(errors,['disk full']);
  fail=false; await run(); assert.equal(prepared.value,true); assert.deepEqual(calls.at(-1),['C:/Backups/old.zip','Work']);
});

test('removing either a root or a child stages exclusion rather than deleting photo and People records', () => {
  for (const path of ['C:/Photos','C:/Photos/Trips']) {
    const ops = [], showRemoveConfirm = ref(true);
    const run = handler('components/FolderManager.vue', 'confirmRemove', { selected:ref({path}), showRemoveConfirm,
      isPendingRoot:()=>false, stageLocal:op=>ops.push(op) });
    run(); assert.deepEqual(ops,[{kind:'rule',path,mode:'exclude'}]); assert.equal(showRemoveConfirm.value,false);
  }
});

test('single-catalogue UI compiles without exposing library management', () => {
  for (const name of ['views/Home.vue','views/Settings.vue','components/BackupDialog.vue','components/RestoreDialog.vue','components/FolderManager.vue','components/Content.vue']) {
    const source = read(name), {descriptor,errors} = parse(source);
    assert.deepEqual(errors,[]);
    const script = compileScript(descriptor,{id:name});
    assert.deepEqual(compileTemplate({source:descriptor.template.content,filename:name,id:name,compilerOptions:{bindingMetadata:script.bindings}}).errors,[]);
    assert.doesNotMatch(source,/ManageLibraries|libraries-settings-confirmed|switchLibrary\(/);
  }
  const settings = read('views/Settings.vue');
  assert.doesNotMatch(settings,/data-libraries-settings|data-settings-tab="8"/);
  assert.match(settings,/cleanCatalogueCache/);
});
