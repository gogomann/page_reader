<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from 'vue';
import { isTauri } from '@tauri-apps/api/core';
import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager';
import { Compartment, Prec, EditorState, StateEffect, StateField } from '@codemirror/state';
import { Decoration, EditorView, keymap, WidgetType, type DecorationSet } from '@codemirror/view';
import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import type { EditorMark } from './types';
import { intersects } from './textMarks';
const props = defineProps<{ modelValue: string; marks: EditorMark[]; disabled: boolean; readOnly?:boolean; canSplit?:boolean; canRenderSelection?:boolean; documentId: string }>();
const emit = defineEmits<{ input: [text: string]; selection: [range: { from: number; to: number }]; mark: [ids: string[]]; check: [grammar: boolean]; splitSelection:[range:{from:number;to:number}]; renderSelection:[range:{from:number;to:number}]; error: [message: string] }>();
const host = ref<HTMLDivElement>();
const menu = ref<{ x: number; y: number; from:number; to:number }>();
let view: EditorView | undefined;
function openContextMenu(x:number,y:number) {if(props.disabled || !view)return;const {from,to}=view.state.selection.main;menu.value={x:Math.max(0,Math.min(x,window.innerWidth-235)),y:Math.max(0,Math.min(y,window.innerHeight-280)),from,to};}
function splitSelection() {const range=menu.value;menu.value=undefined;if(range && range.from<range.to && props.canSplit && !props.disabled)emit('splitSelection',{from:range.from,to:range.to});}
function renderSelection() {const range=menu.value;menu.value=undefined;if(range && range.from<range.to && props.canRenderSelection && !props.disabled)emit('renderSelection',{from:range.from,to:range.to});}
const editable = new Compartment();
const setMarks = StateEffect.define<EditorMark[]>();
function attributes(mark: EditorMark) { return { 'data-mark-id': mark.id, tabindex: '0', role: 'button', 'aria-label': mark.label || (mark.color === 'red' ? 'Fehler: Möglichkeiten anzeigen' : mark.color === 'orange' ? 'Mehrere Versionen anzeigen' : 'Aktuelle Änderung anzeigen'), title:mark.label || '' }; }
class EmptyChange extends WidgetType {
  constructor(readonly mark: EditorMark) { super(); }
  toDOM() { const span = document.createElement('span'); span.className = `text-mark mark-${this.mark.color} deleted-mark`; Object.entries(attributes(this.mark)).forEach(([k,v])=>span.setAttribute(k,v)); span.textContent = this.mark.label ? '◆' : '∅'; return span; }
  ignoreEvent() { return false; }
}
function decorations(marks: EditorMark[], length: number): DecorationSet {
  const valid=marks.filter(m=>m.from>=0 && m.to<=length && m.to>=m.from);
  const boundaries=[...new Set(valid.flatMap(m=>[m.from,m.to]))].sort((a,b)=>a-b);
  const ranges=[];
  const priority={green:0,orange:1,red:2};
  for(let i=0;i<boundaries.length-1;i++) {
    const from=boundaries[i]!,to=boundaries[i+1]!;
    const mark=valid.filter(m=>m.from<=from && m.to>=to && m.from!==m.to).sort((a,b)=>priority[b.color]-priority[a.color])[0];
    if(mark) ranges.push(Decoration.mark({class:`text-mark mark-${mark.color}`,attributes:attributes(mark)}).range(from,to));
  }
  for(const mark of valid.filter(m=>m.from===m.to)) ranges.push(Decoration.widget({widget:new EmptyChange(mark),side:1}).range(mark.from));
  return Decoration.set(ranges,true);
}
const marksField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value,tr) { value=value.map(tr.changes); for(const effect of tr.effects) if(effect.is(setMarks)) value=decorations(effect.value,tr.state.doc.length); return value; },
  provide: field => EditorView.decorations.from(field),
});
function openMark(event: Event) {
  const target = (event.target as HTMLElement).closest('[data-mark-id]');
  if (!target) return false;
  const mark = props.marks.find(m=>m.id===target.getAttribute('data-mark-id'));
  if (mark) emit('mark', props.marks.filter(m=>intersects(m,mark)).map(m=>m.id));
  return Boolean(mark);
}
function extensions() { return [
  EditorState.lineSeparator.of('\n'), history(), keymap.of([...defaultKeymap,...historyKeymap]), EditorView.lineWrapping, marksField,
  editable.of([EditorView.editable.of(!props.disabled),EditorState.readOnly.of(props.disabled || Boolean(props.readOnly))]),
  EditorView.contentAttributes.of({ 'aria-label':'Lesefassung bearbeiten', spellcheck:'false' }),
  EditorView.updateListener.of(update=>{
    if(update.docChanged) emit('input',update.state.doc.toString());
    if(update.selectionSet || update.docChanged) { const {from,to}=update.state.selection.main; emit('selection',{from,to}); }
  }),
  Prec.highest(EditorView.domEventHandlers({
    click: event=>{ menu.value=undefined; return openMark(event); },
    keydown: event=>{ if(event.key==='ContextMenu' || (event.shiftKey && event.key==='F10')) {event.preventDefault();const rect=view?.dom.getBoundingClientRect();openContextMenu(rect?.left ?? 0,rect?.top ?? 0);return true;} if ((event.key==='Enter' || event.key===' ') && (event.target as HTMLElement).hasAttribute('data-mark-id')) { event.preventDefault(); return openMark(event); } return false; },
    contextmenu: event=>{ event.preventDefault(); openContextMenu(event.clientX,event.clientY); return true; },
  })),
]; }
function reset() {
  menu.value=undefined;
  if(!view) return;
  view.setState(EditorState.create({doc:props.modelValue,extensions:extensions()}));
  view.dispatch({effects:setMarks.of(props.marks)});
  emit('selection',{from:0,to:0});
}
function replaceText(text: string) { menu.value=undefined;view?.dispatch({changes:{from:0,to:view.state.doc.length,insert:text}}); }
function select(from:number,to:number,focus=true) { view?.dispatch({selection:{anchor:from,head:to},effects:EditorView.scrollIntoView(from)}); if(focus) view?.focus(); }
function selectionRange(){const range=view?.state.selection.main;return range?{from:range.from,to:range.to}:{from:0,to:0};}
async function clipboard(paste:boolean) {
  menu.value=undefined;
  if(!view) return;
  try {
    const {from,to}=view.state.selection.main; const originalDoc=view.state.doc; const documentId=props.documentId;
    if(paste) { const text=isTauri() ? await readText() : await navigator.clipboard.readText(); if(props.disabled || props.readOnly || props.documentId!==documentId || view.state.doc!==originalDoc) return; view.dispatch({changes:{from,to,insert:text},selection:{anchor:from+text.length}}); }
    else { const text=view.state.sliceDoc(from,to); if(isTauri()) await writeText(text); else await navigator.clipboard.writeText(text); }
    view.focus();
  } catch { emit('error',paste?'Einfügen über ⌘/Ctrl V verwenden. Die Zwischenablage ist hier nicht verfügbar.':'Kopieren über ⌘/Ctrl C verwenden. Die Zwischenablage ist hier nicht verfügbar.'); }
}
function check(grammar:boolean) { menu.value=undefined; emit('check',grammar); }
function dismiss(event:PointerEvent) { if(!(event.target as HTMLElement).closest('.editor-context-menu')) menu.value=undefined; }
function escape(event:KeyboardEvent) { if(event.key==='Escape') { menu.value=undefined; view?.focus(); } }
onMounted(()=>{ view=new EditorView({state:EditorState.create({doc:props.modelValue,extensions:extensions()}),parent:host.value}); view.dispatch({effects:setMarks.of(props.marks)}); window.addEventListener('pointerdown',dismiss); window.addEventListener('keydown',escape); });
watch(()=>props.documentId,reset);
watch(()=>props.modelValue,text=>{ if(view && view.state.doc.toString()!==text) replaceText(text); });
watch(()=>[props.disabled,props.readOnly],([disabled,readOnly])=>{ view?.dispatch({effects:editable.reconfigure([EditorView.editable.of(!disabled),EditorState.readOnly.of(Boolean(disabled || readOnly))])}); });
watch(()=>props.marks,marks=>view?.dispatch({effects:setMarks.of(marks)}),{deep:true});
onUnmounted(()=>{view?.destroy();window.removeEventListener('pointerdown',dismiss);window.removeEventListener('keydown',escape);});
defineExpose({select,selectionRange,replaceText,openContextMenu});
</script>
<template>
  <div ref="host" class="annotated-editor" />
  <Teleport to="body"><div v-if="menu" class="editor-context-menu" role="menu" aria-label="Textaktionen" :style="{left:`${menu.x}px`,top:`${menu.y}px`}">
    <button role="menuitem" @click="clipboard(false)">Kopieren <kbd>⌘/Ctrl C</kbd></button>
    <button v-if="!readOnly" role="menuitem" @click="clipboard(true)">Einfügen <kbd>⌘/Ctrl V</kbd></button>
    <button role="menuitem" @click="select(0,modelValue.length); menu=undefined">Alles auswählen <kbd>⌘/Ctrl A</kbd></button>
    <button v-if="canSplit" role="menuitem" :disabled="disabled || menu.from===menu.to" @mousedown.prevent @click="splitSelection">Auswahl in Blöcke</button>
    <button v-if="canRenderSelection" role="menuitem" :disabled="disabled || menu.from===menu.to" @mousedown.prevent @click="renderSelection">Markierte Passage vertonen</button>
    <hr v-if="!readOnly"><button v-if="!readOnly" role="menuitem" @click="check(false)">Rechtschreibung prüfen</button><button v-if="!readOnly" role="menuitem" @click="check(true)">Grammatik prüfen</button>
  </div></Teleport>
</template>
