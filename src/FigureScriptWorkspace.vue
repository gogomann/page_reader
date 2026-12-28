<script setup lang="ts">
import {computed,nextTick,onMounted,ref,watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import type {CharacterVoice,FigureScriptState,Settings} from './types';
import {applySpeakerAssignments,buildFigureScript,buildFigureScriptLlmTasks,editFigureScriptText,locateFigureScriptBlocks,type FigureScriptBlock,type FigureScriptResult} from './figureScript';
import {byteOffset} from './textNavigation';

const props=defineProps<{documentId:string;revision:number;text:string;originalText:string;settings:Settings;saveText:(text:string)=>Promise<number>;focusRange?:{startByte:number;endByte:number}|null;figureFilter?:string}>();
const emit=defineEmits<{busy:[value:boolean];error:[value:unknown];figures:[value:{name:string;count:number}[]];'update:figureFilter':[value:string]} >();
const blocks=ref<FigureScriptBlock[]>([]),working=ref(false),message=ref(''),knownFigures=ref<string[]>([]);
const editingId=ref(''),editingText=ref(''),scriptList=ref<HTMLElement|null>(null),focusedBlockId=ref('');
const stale=ref(false);
let localVersion=0;
const scriptFigures=computed(()=>[...new Set(['Erzähler',...blocks.value.filter(b=>!b.skip && b.speaker!=='?').map(b=>b.speaker)])]);
const speakerName=(speaker:string)=>speaker==='?'?'?':speaker.replace(/\?$/u,'').trim();
const visibleBlocks=computed(()=>props.figureFilter?blocks.value.filter(b=>b.id===editingId.value || (!b.skip && speakerName(b.speaker)===props.figureFilter)):blocks.value);
const figureCounts=computed(()=>{const counts=new Map<string,number>();for(const b of blocks.value)if(!b.skip)counts.set(speakerName(b.speaker),(counts.get(speakerName(b.speaker)) ?? 0)+1);return [...counts].map(([name,count])=>({name,count}));});
watch(figureCounts,value=>{emit('figures',value);if(props.figureFilter && blocks.value.length && !value.some(f=>f.name===props.figureFilter))emit('update:figureFilter','');},{immediate:true});
watch(()=>props.figureFilter,()=>{void nextTick(()=>{if(scriptList.value)scriptList.value.parentElement!.scrollTop=0;});});
const generated=computed(()=>blocks.value.length>0);
const openCount=computed(()=>blocks.value.filter(b=>b.speaker==='?' || b.confidence==='open').length);

async function ensureFigureTemplates(names:string[],characters:CharacterVoice[]){
  const existing=new Set(characters.map(c=>c.name.toLocaleLowerCase('de-DE')));
  for(const name of names){
    const clean=name.replace(/\?$/u,'').trim();
    if(!clean || clean==='?' || existing.has(clean.toLocaleLowerCase('de-DE')))continue;
    const character:CharacterVoice={id:'',name:clean,provider:'',model:'',voiceId:'',direction:'',voicePresetId:null,pace:1,pauseMs:0};
    characters=await invoke<CharacterVoice[]>('save_project_character',{documentId:props.documentId,character});
    existing.add(clean.toLocaleLowerCase('de-DE'));
  }
  knownFigures.value=characters.map(c=>c.name);
}
async function storeScript(expectedRevision=props.revision,nextBlocks=blocks.value){
  const state=await invoke<FigureScriptState>('save_figure_script',{documentId:props.documentId,expectedRevision,blocks:nextBlocks});
  stale.value=state.stale;
}
function beginEdit(block:FigureScriptBlock){if(working.value || editingId.value)return;editingId.value=block.id;editingText.value=block.text;emit('busy',true);}
function finishEdit(){editingId.value='';editingText.value='';emit('busy',false);}
async function saveBlock(block:FigureScriptBlock){
 if(working.value || editingId.value!==block.id)return;working.value=true;message.value='';
 try{
  const nextText=editFigureScriptText(props.text,blocks.value,block.id,editingText.value),nextBlocks=blocks.value.map(item=>item.id===block.id?{...item,text:editingText.value}:item);
  const revision=await props.saveText(nextText);blocks.value=nextBlocks;await storeScript(revision,nextBlocks);message.value='Textblock gespeichert. Die Änderung ist jetzt auch unter „Original & Änderungen“ sichtbar.';finishEdit();
 }catch(e){emit('error',e);}finally{working.value=false;}
}
async function deleteBlock(block:FigureScriptBlock){
 if(working.value || !window.confirm('Diesen Textblock aus der Lesefassung löschen? Die Änderung kann unter „Original & Änderungen“ rückgängig gemacht werden.'))return;
 working.value=true;emit('busy',true);message.value='';
 try{const nextText=editFigureScriptText(props.text,blocks.value,block.id,null),nextBlocks=blocks.value.filter(item=>item.id!==block.id);const revision=await props.saveText(nextText);blocks.value=nextBlocks;await storeScript(revision,nextBlocks);message.value='Textblock gelöscht. Die Änderung ist jetzt auch unter „Original & Änderungen“ sichtbar.';finishEdit();}
 catch(e){emit('error',e);}finally{working.value=false;if(editingId.value!==block.id)emit('busy',false);}
}
async function assignSpeaker(block:FigureScriptBlock,value:string){
 const speaker=value.replace(/^\[|\]$/gu,'').trim()||'?';if(working.value || speaker===block.speaker)return;
 working.value=true;emit('busy',true);message.value='';
 try{const characters=await invoke<CharacterVoice[]>('get_project_characters',{documentId:props.documentId});await ensureFigureTemplates([speaker],characters);const nextBlocks=blocks.value.map(item=>item.id===block.id?{...item,speaker,confidence:speaker==='?'?'open' as const:'certain' as const}:item);await storeScript(props.revision,nextBlocks);blocks.value=nextBlocks;message.value=speaker==='?'?'Sprecher wieder als offen markiert.':`Sprecher „${speaker}“ gespeichert${knownFigures.value.some(name=>name.toLocaleLowerCase('de-DE')===speaker.toLocaleLowerCase('de-DE'))?' und in Blatt 03 verfügbar.':'.'}`;}
 catch(e){emit('error',e);}finally{working.value=false;emit('busy',false);}
}
async function focusRequestedBlock(){
 const range=props.focusRange;if(!range || !blocks.value.length){focusedBlockId.value='';return;}
 try{const locations=locateFigureScriptBlocks(props.text,blocks.value);const target=locations.find(location=>{const from=byteOffset(props.text,location.from),to=byteOffset(props.text,location.to);return range.startByte<to && range.endByte>from;}) ?? locations.find(location=>byteOffset(props.text,location.from)>=range.startByte);focusedBlockId.value=target?.id ?? '';if(target && props.figureFilter && !visibleBlocks.value.some(b=>b.id===target.id))emit('update:figureFilter','');await nextTick();if(target)scriptList.value?.querySelector<HTMLElement>(`[data-script-block-id="${target.id}"]`)?.scrollIntoView?.({block:'center'});}catch{focusedBlockId.value='';}
}
async function convert(legacy=false){
  if(working.value)return;localVersion++;working.value=true;emit('busy',true);message.value='';
  try{
    const characters=await invoke<CharacterVoice[]>('get_project_characters',{documentId:props.documentId});
    knownFigures.value=characters.map(c=>c.name);
    const result=legacy
      ? buildFigureScript(props.text,knownFigures.value)
      : await invoke<FigureScriptResult>('convert_hoerspiel_script',{text:props.text,figures:characters.filter(c=>c.voiceId || c.voicePresetId).map(c=>c.name)});
    blocks.value=result.blocks;
    await ensureFigureTemplates(result.figures,characters);
    await storeScript();
    message.value=`Figuren-Skript erstellt: ${blocks.value.length} Abschnitte, ${openCount.value} offene Sprecher. Erkannte Figuren wurden als Vorlagen ohne aktive Voice angelegt.`;
    const genders=Object.entries(result.genders ?? {}).map(([name,gender])=>`${name} (${gender==='maennlich'?'m':gender==='weiblich'?'w':'?'})`);
    if(genders.length)message.value+=` Figuren: ${genders.join(', ')}.`;
  }catch(e){emit('error',e);}finally{working.value=false;emit('busy',false);}
}
async function completeWithLlm(){
  if(working.value || !generated.value)return;working.value=true;emit('busy',true);message.value='';
  try{
    const taskSheet=buildFigureScriptLlmTasks(blocks.value,knownFigures.value);
    const assignments:{id:string;speaker:string|null}[]=[];
    for(let start=0;start<taskSheet.length;start+=50) assignments.push(...await invoke<{id:string;speaker:string|null}[]>('assign_script_speakers',{blocks:taskSheet.slice(start,start+50),figures:knownFigures.value}));
    blocks.value=applySpeakerAssignments(blocks.value,assignments);
    const characters=await invoke<CharacterVoice[]>('get_project_characters',{documentId:props.documentId});
    await ensureFigureTemplates(blocks.value.map(b=>b.speaker),characters);
    await storeScript();
    message.value=`LLM-Aufgabenzettel geprüft und übernommen. ${openCount.value} Sprecher bleiben offen und können später von Hand gesetzt werden.`;
  }catch(e){emit('error',e);}finally{working.value=false;emit('busy',false);}
}
async function activateForBlocks(){
  if(working.value || !generated.value || stale.value)return;
  if(!window.confirm('Die aktuelle Blockaufteilung in Blatt 04 durch dieses Figuren-Skript ersetzen? Bereits vorhandene Aufnahmen oder Sounds werden geschützt und verhindern die Aktion.'))return;
  working.value=true;emit('busy',true);message.value='';
  try{const result=await invoke<{blocks:unknown[]}>('apply_figure_script_to_blocks',{documentId:props.documentId,expectedRevision:props.revision});message.value=`Figuren-Skript für Blatt 04 aktiviert: ${result.blocks.length} Blöcke mit den zugeordneten Figuren.`;}catch(e){emit('error',e);}finally{working.value=false;emit('busy',false);}
}
function flushPending(){if(editingId.value || working.value)throw new Error('Figuren-Skriptblock noch offen. Bitte speichern, löschen oder abbrechen.');}
defineExpose({flushPending});
watch(()=>[props.focusRange?.startByte,props.focusRange?.endByte,props.text,blocks.value.length],()=>{void focusRequestedBlock();},{flush:'post'});
onMounted(()=>{void (async()=>{const requestedVersion=localVersion;try{const [state,characters]=await Promise.all([invoke<FigureScriptState|undefined>('get_figure_script',{documentId:props.documentId}),invoke<CharacterVoice[]>('get_project_characters',{documentId:props.documentId})]);knownFigures.value=characters.map(character=>character.name);if(requestedVersion!==localVersion || !state || !Array.isArray(state.blocks))return;blocks.value=state.blocks;stale.value=state.stale;if(state.blocks.length)message.value=state.stale?'Gespeichertes Figuren-Skript geladen. Der Text wurde danach geändert; nur auf deinen Klick wird es neu erzeugt.':'Gespeichertes Figuren-Skript geladen – kein neuer LLM-Lauf nötig.';await focusRequestedBlock();}catch(e){emit('error',e);}})();});
</script>

<template>
 <section class="figure-script-workspace" aria-label="Figuren-Skript">
  <header class="figure-script-heading"><div><span class="eyebrow">HÖRBUCH-EBENE</span><h2>Figuren-Skript</h2><p>Jeder Textabschnitt erhält sichtbar einen Sprecher. Unsichere Stellen bleiben markiert, statt still geraten zu werden.</p></div><div class="figure-script-actions"><button type="button" :disabled="working" @click="convert()">{{ generated?'Regeln erneut anwenden':'Text in Figuren-Skript wandeln' }}</button><button type="button" class="primary" :disabled="working || !generated || !settings.baseUrl || !settings.model" @click="completeWithLlm">Skript per LLM prüfen &amp; ergänzen</button><button type="button" :disabled="working || !generated || stale" @click="activateForBlocks">Für Blatt 04 aktivieren</button><button type="button" :disabled="working" @click="convert(true)">Alte Version *</button></div></header>
  <p v-if="!settings.baseUrl || !settings.model" class="script-hint">Für den zweiten Durchlauf zuerst unter Einstellungen → LLM einen Anbieter und ein Modell wählen. Der lokale erste Durchlauf funktioniert ohne KI.</p>
  <p v-if="stale" class="script-hint"><strong>Gespeicherte Ansicht beibehalten.</strong> Der Lesetext ist inzwischen neuer. Das Skript bleibt unverändert sichtbar, bis du ausdrücklich „Regeln erneut anwenden“ klickst; erst danach wäre ein weiterer LLM-Durchlauf optional.</p>
  <div v-if="!generated" class="script-empty"><strong>Noch kein Figuren-Skript erzeugt.</strong><p>Der erste Klick arbeitet lokal und konservativ. Danach prüft dein LLM den erzeugten Aufgabenzettel mit Text, Regelvorschlag, Kontext und Figurenkandidaten.</p></div>
  <datalist id="figure-script-speakers"><option value="?"></option><option v-for="name in scriptFigures" :key="name" :value="name"></option></datalist>
  <div v-if="generated" ref="scriptList" class="figure-script-list">
   <article v-for="block in visibleBlocks" :key="block.id" :data-script-block-id="block.id" class="figure-script-block" :class="[block.confidence,{focused:block.id===focusedBlockId,skipped:block.skip}]"><header><label :for="`script-speaker-${block.id}`">[<input :id="`script-speaker-${block.id}`" class="script-speaker-input" :value="block.speaker" list="figure-script-speakers" maxlength="80" :disabled="working || !!editingId" aria-label="Sprecher dieses Textblocks" @change="assignSpeaker(block,($event.target as HTMLInputElement).value)">]</label><small>{{ block.skip?'Begleitsatz · wird nicht gesprochen':block.confidence==='certain'?'sicher':block.confidence==='suggested'?'Vorschlag · prüfen':'Sprecher offen' }}</small><button type="button" class="script-edit-block" :disabled="working || !!editingId" :aria-label="`Textblock von ${block.speaker} bearbeiten`" @click="beginEdit(block)">✎</button></header><hr><template v-if="editingId===block.id"><textarea v-model="editingText" class="script-block-editor" rows="6" :disabled="working" aria-label="Textblock bearbeiten"></textarea><div class="script-block-actions"><button type="button" class="primary" :disabled="working || !editingText.trim() || editingText===block.text" @click="saveBlock(block)">Textblock speichern</button><button type="button" :disabled="working" @click="finishEdit">Abbrechen</button><button type="button" class="danger" :disabled="working" @click="deleteBlock(block)">Block löschen</button></div></template><p v-else @dblclick="beginEdit(block)">{{ block.text }}</p></article>
  </div>
  <p v-if="message" role="status" class="success-message">{{ message }}</p>
  <details v-if="generated" class="script-original"><summary>Originalfassung daneben prüfen</summary><pre>{{ originalText }}</pre></details>
 </section>
</template>
