<script setup lang="ts">
import {computed,onMounted,onUnmounted,ref,watch,nextTick} from 'vue';
import {save} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {voiceLabel} from './voiceInfo';
import BookMap from './BookMap.vue';
import ResizeHandle from './ResizeHandle.vue';
import {usePanelWidth} from './panelWidth';
import {compactText} from './compactText';
import {speakerMentions} from './speakerDetection';
import TakeDetails from './TakeDetails.vue';
import AnnotatedEditor from './AnnotatedEditor.vue';
import {byteOffset,characterOffset} from './textNavigation';
import type {BlockWorkspace,CharacterVoice,Settings,SpeechBlock,AudioTake,VoiceLibrary,VoiceAssignment,VoiceSample,AudioCue,EditorMark,SourceStructure} from './types';
const props=defineProps<{documentId:string;title:string;settings:Settings}>();
const emit=defineEmits<{busy:[value:boolean];error:[value:unknown];editText:[range:{startByte:number;endByte:number}];settings:[];characters:[]}>();
const data=ref<BlockWorkspace|null>(null);
const columnsHost=ref<HTMLElement>();
const {width:regieWidth,maximum:regieMax}=usePanelWidth('audiobook-studio.regie-width',290,220,560,columnsHost,273);
const structure=ref<SourceStructure['entries']>([]);
const structureKind=ref<SourceStructure['kind']>('paragraphs');
const structureNotice=ref('');
const alternateBlocks=computed(()=>{let index=0;return new Map(data.value?.blocks.map(b=>[b.id,b.text.trim()?index++%2===1:false]));});
const compactBlocks=computed(()=>new Map(data.value?.blocks.map(b=>[b.id,compactText(b.text)])));
function mentions(b:SpeechBlock){return speakerMentions(b.text,data.value?.characters.map(c=>c.name) ?? []);}
function speakerMarks(b:SpeechBlock):EditorMark[]{const compact=compactBlocks.value.get(b.id);return mentions(b).filter(m=>!m.known).map((m,index)=>({id:`speaker:${index}`,from:compact?.toDisplay(m.from) ?? m.from,to:compact?.toDisplay(m.to) ?? m.to,color:'red',label:`Figur „${m.name}“ in 03 Figuren & Stimmen anlegen`}));}
function speakerParts(b:SpeechBlock){const display=compactBlocks.value.get(b.id)?.text ?? b.text,marks=speakerMarks(b);let at=0;const parts:{text:string;unknown:boolean;name?:string}[]=[];for(const mark of marks){if(mark.from<at || mark.to<=mark.from)continue;if(mark.from>at)parts.push({text:display.slice(at,mark.from),unknown:false});parts.push({text:display.slice(mark.from,mark.to),unknown:true,name:mentions(b).find(m=>`Figur „${m.name}“ in 03 Figuren & Stimmen anlegen`===mark.label)?.name});at=mark.to;}if(at<display.length)parts.push({text:display.slice(at),unknown:false});return parts;}
const visibleRange=ref({start:0,end:0});
watch(()=>data.value?.revision,async revision=>{if(revision===undefined)return;try {const result=await invoke<SourceStructure>('get_block_structure',{documentId:props.documentId,revision});if(data.value?.revision===revision){structure.value=Array.isArray(result?.entries)?result.entries:[];structureKind.value=result?.kind ?? 'paragraphs';structureNotice.value=result?.warnings?.join(' ') || '';}} catch {structure.value=[];structureKind.value='paragraphs';structureNotice.value='Kapitel-/Seitengrenzen konnten nicht geladen werden.';}});
const working=ref(false),selectedId=ref('');
const batchSelection=ref<string[]>([]);
const batchSelectionSet=computed(()=>new Set(batchSelection.value));
const batchButtonLabel=computed(()=>batchSelection.value.length?'Markierte Blöcke vertonen':'Alle Blöcke vertonen');
const batchProgress=ref<{done:number;total:number;block:number}|null>(null);
const batchCancelRequested=ref(false);
const showExcluded=ref(false);
const selected=computed(()=>data.value?.blocks.find(b=>b.id===selectedId.value));
const selection=ref({from:0,to:0});
const form=ref({characterId:'',direction:'',note:'',pace:1,pauseMs:0,voice:null as VoiceAssignment|null,cues:[] as AudioCue[]});
const tagChoice=ref('');
const library=ref<VoiceLibrary>({sampleText:'',voices:[],samples:[],presets:[]});
const editingBlock=ref(false);
async function loadLibrary() {const result=await invoke<VoiceLibrary>('get_voice_library');if(result && Array.isArray(result.voices)) library.value=result;}
const message=ref('');
const allTakes=ref<AudioTake[]>([]);
const takes=ref<AudioTake[]>([]),audioUrl=ref(''),playingTake=ref(''),audioLabel=ref('');
const audioPlayer=ref<HTMLAudioElement|null>(null),audioInfo=ref<HTMLElement|null>(null);
function clearPlayer() {if(audioUrl.value) URL.revokeObjectURL(audioUrl.value);audioUrl.value='';playingTake.value='';}
let takeRequest=0;
async function loadTakes() {
 if(!selectedId.value) return;
 const blockId=selectedId.value,request=++takeRequest;
 const [rows,history]=await Promise.all([invoke<AudioTake[]>('list_audio',{documentId:props.documentId,blockId}),invoke<AudioTake[]>('list_document_audio',{documentId:props.documentId})]);
 if(request===takeRequest && selectedId.value===blockId) {takes.value=Array.isArray(rows)?rows:[];allTakes.value=Array.isArray(history)?history:[];}
}
const takeCounts=computed(()=>{const counts=new Map<string,number>();for(const take of allTakes.value)if(take.blockId)counts.set(take.blockId,(counts.get(take.blockId)??0)+1);return counts;});
async function activateTake(take:AudioTake){await task(async()=>{await invoke('activate_audio',{documentId:props.documentId,blockId:selectedId.value,takeId:take.id});await loadTakes();message.value='Diese Aufnahme ist für die Timeline aktiv.';});}
async function deleteTake(take:AudioTake){if(!window.confirm('Diese Aufnahme und ihre Audiodateien endgültig löschen?'))return;await task(async()=>{await invoke('delete_audio',{takeId:take.id});if(playingTake.value===take.id)clearPlayer();await loadTakes();message.value='Aufnahme gelöscht.';});}
async function playLoaded(){await nextTick();audioInfo.value?.scrollIntoView?.({block:'nearest'});try{await audioPlayer.value?.play();}catch{message.value='Automatische Wiedergabe wurde verhindert. Bitte den Player hier starten.';}}
async function listen(id:string,label:string) {
 const bytes=await invoke<ArrayBuffer>('read_audio',{takeId:id});
 clearPlayer();audioUrl.value=URL.createObjectURL(new Blob([bytes],{type:'audio/wav'}));playingTake.value=id;audioLabel.value=label;
 await playLoaded();
}
async function listenVoiceSample(sample:VoiceSample) {await task(async()=>{
 const bytes=await invoke<ArrayBuffer>('read_voice_sample',{sampleId:sample.id});clearPlayer();audioUrl.value=URL.createObjectURL(new Blob([bytes],{type:'audio/wav'}));audioLabel.value=`Hörprobe · ${selectedVoice.value?.name || sample.voiceId} · ${sample.input.model}`;
 await playLoaded();
});}
async function renderBlock(onlySelection=false,selectedRange=selection.value) {
 const range={...selectedRange},text=selected.value?.text ?? '';
 const bytes=onlySelection?[byteOffset(text,range.from),byteOffset(text,range.to)]:null;
 await task(async()=>{
 if(configDirty.value) await saveForm();
 if(!onlySelection && selected.value?.reviewRequired && selectedVoice.value?.voiceId)await command({kind:'confirmAssignments',blockIds:[selected.value.id]});
 const args:Record<string,unknown>={documentId:props.documentId,blockId:selectedId.value,character:null,previewText:null};
 if(bytes) Object.assign(args,{selection:bytes,expectedGeneration:data.value?.generation,expectedRevision:data.value?.currentRevision});
 const id=await invoke<string>('render_audio',args);
 await loadTakes();await listen(id,onlySelection?'Auswahlaufnahme':'Blockaufnahme');message.value=`${onlySelection?'Auswahl':'Block'} vertont und gespeichert.`;
});}
async function exportTake(id:string) {await task(async()=>{
 const path=await save({title:'Audio exportieren',defaultPath:`${props.title}-${id.slice(0,8)}.wav`,filters:[{name:'WAV-Audio',extensions:['wav']}]});
 if(path) {await invoke('export_audio',{takeId:id,path});message.value='WAV-Audio exportiert.';}
});}
async function exportOriginal(take:AudioTake) {await task(async()=>{
 const format=take.originalFormat;if(!format) return;
 const path=await save({title:'Anbieterdatei exportieren',defaultPath:`${props.title}-${take.id.slice(0,8)}.${format}`,filters:[{name:format.toUpperCase(),extensions:[format]}]});
 if(path) {await invoke('export_audio_original',{takeId:take.id,path});message.value='Anbieterdatei exportiert.';}
});}
watch(selectedId,()=>{clearPlayer();void loadTakes().catch(e=>emit('error',e));});
watch(()=>props.settings,()=>{void Promise.all([loadTakes(),loadLibrary()]).catch(e=>emit('error',e));});

const readingColumn=ref<HTMLElement|null>(null);
const blockTextEditors=ref<InstanceType<typeof AnnotatedEditor>[]>([]);
const readingStyle=computed(()=>({fontSize:`${props.settings.fontSize}px`,lineHeight:props.settings.lineHeight,fontFamily:props.settings.fontFamily==='sans'?'Avenir Next, Avenir, sans-serif':"'Iowan Old Style', Georgia, serif"}));
function scrollToBlock(id:string) {readingColumn.value?.querySelector<HTMLElement>(`[data-block-id="${id}"]`)?.scrollIntoView?.({block:'nearest'});}
async function activateText(b:SpeechBlock,event:MouseEvent) {
 if(working.value || characterOpen.value) return;
 const element=event.currentTarget as HTMLElement, native=window.getSelection();
 let from=0,to=0;
 if(native?.rangeCount) {
   const range=native.getRangeAt(0);
   if(element.contains(range.startContainer) && element.contains(range.endContainer)) {
     const before=range.cloneRange();before.selectNodeContents(element);before.setEnd(range.startContainer,range.startOffset);
     from=before.toString().length;to=from+range.toString().length;
   } else if(!native.isCollapsed) {message.value='Zum Teilen oder Vertonen bitte innerhalb eines Blocks markieren.';return;}
 }
 await choose(b,false);await nextTick();if(selectedId.value!==b.id) return;updateSelection(b,{from,to});blockTextEditors.value[0]?.select?.(from,to,false);
}
function updateSelection(block:SpeechBlock,range:{from:number;to:number}) {const display=compactBlocks.value.get(block.id);selection.value={from:display?.toOriginal(range.from) ?? range.from,to:display?.toOriginal(range.to) ?? range.to};}
async function contextInactive(block:SpeechBlock,event:MouseEvent) {event.preventDefault();await activateText(block,event);if(selectedId.value===block.id)blockTextEditors.value[0]?.openContextMenu?.(event.clientX,event.clientY);}
function rejectCrossBlock(event:MouseEvent) {const range=window.getSelection();if(!range || range.isCollapsed || !range.rangeCount)return;const r=range.getRangeAt(0);const section=(n:Node)=>(n.nodeType===Node.ELEMENT_NODE?n as Element:n.parentElement)?.closest('[data-block-id]');if(section(r.startContainer)!==section(r.endContainer)){event.preventDefault();event.stopPropagation();message.value='Zum Teilen bitte innerhalb eines Blocks markieren.';}}
function splitRange(block:SpeechBlock,range:{from:number;to:number}) {updateSelection(block,range);void splitSelected();}
function renderRange(block:SpeechBlock,range:{from:number;to:number}) {updateSelection(block,range);void renderBlock(true,{...selection.value});}
let viewportFrame=0;
let readingObserver:ResizeObserver|undefined;
watch(readingColumn,element=>{readingObserver?.disconnect();if(element && typeof ResizeObserver!=='undefined') {readingObserver=new ResizeObserver(scheduleViewport);readingObserver.observe(element);}},{flush:'post'});
function updateViewport() {
 const el=readingColumn.value;if(!el || !data.value?.blocks.length)return;
 const children=el.children,box=el.getBoundingClientRect();if(!box.height)return;
 function find(y:number) {let lo=0,hi=children.length;while(lo<hi){const mid=(lo+hi)>>>1;if(children[mid]!.getBoundingClientRect().bottom<=y)lo=mid+1;else hi=mid;}return Math.min(lo,children.length-1);}
 const first=data.value.blocks[find(box.top)]!,last=data.value.blocks[find(box.bottom)]!;
 const firstBox=children[find(box.top)]!.getBoundingClientRect(),lastBox=children[find(box.bottom)]!.getBoundingClientRect();const fraction=(y:number,r:DOMRect)=>Math.max(0,Math.min(1,(y-r.top)/Math.max(1,r.height)));
 visibleRange.value={start:first.startByte+(first.endByte-first.startByte)*fraction(box.top,firstBox),end:last.startByte+(last.endByte-last.startByte)*fraction(box.bottom,lastBox)};
}
async function navigateBook(target:{block:SpeechBlock;offset:number}) {await choose(target.block,false);await nextTick();const el=readingColumn.value,node=el?.querySelector<HTMLElement>(`[data-block-id="${target.block.id}"]`);if(!el || !node || !el.clientHeight)return;const box=node.getBoundingClientRect(),host=el.getBoundingClientRect(),ratio=(target.offset-target.block.startByte)/Math.max(1,target.block.endByte-target.block.startByte);el.scrollTop=Math.max(0,el.scrollTop+box.top-host.top+ratio*box.height-el.clientHeight*.25);scheduleViewport();}
function scheduleViewport() {if(viewportFrame)cancelAnimationFrame(viewportFrame);viewportFrame=requestAnimationFrame(()=>{viewportFrame=0;updateViewport();});}
watch(()=>[selectedId.value,data.value?.generation],async()=>{await nextTick();const b=selected.value;if(b)visibleRange.value={start:b.startByte,end:b.endByte};scheduleViewport();});
const configDirty=computed(()=>Boolean(selected.value && (form.value.characterId!==(selected.value.characterId ?? '') || form.value.direction!==selected.value.direction || form.value.note!==(selected.value.note ?? '') || form.value.pace!==selected.value.pace || form.value.pauseMs!==selected.value.pauseMs || JSON.stringify(form.value.voice)!==JSON.stringify(selected.value.voice ?? null) || JSON.stringify(form.value.cues)!==JSON.stringify(selected.value.cues ?? []))));
const characterOpen=ref(false);
const blocked=computed(()=>working.value || configDirty.value || characterOpen.value);
watch(blocked,value=>emit('busy',value),{immediate:true});
const selectedCharacter=computed(()=>data.value?.characters.find(c=>c.id===form.value.characterId));
function voiceForCharacter(c?:CharacterVoice):VoiceAssignment|null {
 if(!c?.voiceId) return null;
 const profile=props.settings.ttsProfiles?.find(p=>`profile:${p.id}`===c.provider);
 const preset=library.value.presets?.find(v=>v.id===c.voicePresetId) ?? library.value.presets?.find(v=>`profile:${v.profileId}`===c.provider && v.voiceId===c.voiceId && v.instruction===c.direction);
 const known=library.value.voices.find(v=>`profile:${v.profileId}`===c.provider && v.voiceId===c.voiceId);
 return {provider:c.provider,providerName:profile?.name || c.provider,model:c.model,voiceId:c.voiceId,name:preset?.name || known?.name || known?.providerName || c.voiceId,gender:preset?.gender || known?.gender || '',age:preset?.age || known?.age || '',description:preset?.instruction || known?.description || ''};
}
function voiceForBlock(b:SpeechBlock) {return b.voice ?? voiceForCharacter(data.value?.characters.find(c=>c.id===b.characterId));}
const selectedVoice=computed(()=>form.value.voice ?? voiceForCharacter(selectedCharacter.value));
const selectedProfile=computed(()=>props.settings.ttsProfiles?.find(p=>`profile:${p.id}`===selectedVoice.value?.provider));
const audioTags=computed(()=>[...new Set([...(selectedProfile.value?.adapter==='elevenlabs' && /^(eleven_multilingual_v2|eleven_flash_v2)/u.test(selectedVoice.value?.model || '') ? ['<break time="1.0s" />'] : []),...(selectedProfile.value?.tags ?? [])])].filter(tag=>!/^\[[\s\S]*\]$/u.test(tag.trim())));
function cueDescription(cue:AudioCue) {const figure=data.value?.characters.find(c=>c.id===cue.characterId)?.name || 'Blockstimme';return `${cue.tag} · ${figure} · ${providerName(cue.provider)}`;}
const cueMarks=computed<EditorMark[]>(()=>selected.value ? form.value.cues.map((cue,index)=>{const original=characterOffset(selected.value!.text,cue.atByte-selected.value!.startByte);const at=compactBlocks.value.get(selected.value!.id)?.toDisplay(original) ?? original;return {id:`cue:${index}`,from:at,to:at,color:'orange',label:`Audio-Tag ${cueDescription(cue)}`};}) : []);
function chooseCharacter() {form.value.voice=null;form.value.cues=[];tagChoice.value='';const character=selectedCharacter.value;if(character){form.value.pace=character.pace ?? 1;form.value.pauseMs=character.pauseMs ?? 0;}}
function addCue() {if(!selected.value || !tagChoice.value || !selectedVoice.value) return;const atByte=selected.value.startByte+byteOffset(selected.value.text,selection.value.from);form.value.cues=[...form.value.cues,{atByte,tag:tagChoice.value,provider:selectedVoice.value.provider,characterId:form.value.characterId || null}].sort((a,b)=>a.atByte-b.atByte);}
function removeCue(index:number) {form.value.cues=form.value.cues.filter((_,i)=>i!==index);}
function showCue(ids:string[]) {if(ids[0]?.startsWith('speaker:')){const mark=selected.value && speakerMarks(selected.value)[Number(ids[0].split(':')[1])];message.value=mark?.label || 'Figur fehlt. Bitte in 03 Figuren & Stimmen anlegen.';return;}const index=Number(ids[0]?.split(':')[1]);const cue=form.value.cues[index];if(cue) message.value=`Audio-Markierung: ${cueDescription(cue)}`;}
const selectedSamples=computed(()=>{const samples=library.value.samples.filter(s=>`profile:${s.profileId}`===selectedVoice.value?.provider && s.voiceId===selectedVoice.value?.voiceId).slice().reverse();return [...samples.filter(s=>s.input.model===selectedVoice.value?.model),...samples.filter(s=>s.input.model!==selectedVoice.value?.model)];});
const assigned=computed(()=>data.value?.blocks.filter(b=>Boolean(voiceForBlock(b)?.voiceId)).length ?? 0);
function providerName(value:string) {return [...(props.settings.ttsProfiles ?? []),...(props.settings.archivedTtsProfiles ?? [])].find(p=>`profile:${p.id}`===value)?.name ?? value;}
function fill() {
 const b=selected.value;
 form.value={characterId:b?.characterId ?? '',direction:b?.direction ?? '',note:b?.note ?? '',pace:b?.pace ?? 1,pauseMs:b?.pauseMs ?? 0,voice:b?.voice ? {...b.voice}:null,cues:b?.cues ? [...b.cues]:[]};editingBlock.value=false;selection.value={from:0,to:0};
}
function toggleBatchSelection(blockId:string,checked:boolean) {batchSelection.value=checked?[...new Set([...batchSelection.value,blockId])]:batchSelection.value.filter(id=>id!==blockId);}
function clearBatchSelection(){batchSelection.value=[];}
async function chooseCompactCharacter(){chooseCharacter();await task(async()=>{await saveForm();message.value='Figur für diesen Block gespeichert.';});}
function install(next:BlockWorkspace,preferred=selectedId.value) {
 const previousStart=selected.value?.startByte ?? 0;
 data.value=next;const available=new Set(next.blocks.map(block=>block.id));batchSelection.value=batchSelection.value.filter(id=>available.has(id));selectedId.value=next.blocks.find(b=>b.id===preferred)?.id ?? next.blocks.find(b=>b.startByte<=previousStart && b.endByte>previousStart)?.id ?? next.blocks[0]?.id ?? '';fill();
}
let pendingTask:Promise<void>|null=null;
async function task(fn:()=>Promise<void>) {
 if(working.value) return;
 working.value=true;message.value='';
 const job=(async()=>{try {await fn();} catch(e) {emit('error',e);} finally {working.value=false;}})();
 pendingTask=job;try {await job;} finally {if(pendingTask===job) pendingTask=null;}
}
async function flushPending() {
 if(pendingTask) await pendingTask;
 if(characterOpen.value) throw new Error('Figur noch geöffnet. Bitte Figur speichern oder Abbrechen wählen.');
 if(configDirty.value) {working.value=true;try {await saveForm();message.value='Zuordnung gespeichert.';} finally {working.value=false;}}
}
defineExpose({flushPending,refreshVoices:loadLibrary});
async function command(operation:Record<string,unknown>) {
 if(!data.value) return;
 try{install(await invoke<BlockWorkspace>('edit_blocks',{documentId:props.documentId,expectedGeneration:data.value.generation,expectedRevision:data.value.currentRevision,operation}));}
 catch(error){
  if(String(error).includes('Blöcke wurden verbunden')){install(await invoke<BlockWorkspace>('get_block_workspace',{documentId:props.documentId}));await loadTakes();}
  throw error;
 }
 await loadTakes();
}
async function autoAssignSpeakers(){if(!data.value || data.value.stale)return;const known=data.value.blocks.some(b=>!b.characterId && !b.voice && !b.reviewRequired && mentions(b).some(m=>m.explicit && m.known));if(known)await command({kind:'autoSpeakers'});}
async function splitAllSpeakers(){await task(async()=>{if(configDirty.value)await saveForm();const before=data.value?.blocks.length??0,assignedBefore=data.value?.blocks.filter(b=>b.characterId).length??0;await command({kind:'splitSpeakers'});const added=(data.value?.blocks.length??0)-before,assignedAfter=data.value?.blocks.filter(b=>b.characterId).length??0;message.value=added || assignedAfter>assignedBefore?`${added} neue Blöcke anhand des Figuren-Skripts oder der Sprecherlabels erstellt; ${Math.max(0,assignedAfter-assignedBefore)} zusätzliche Figuren zugeordnet. Blöcke mit Aufnahmen oder eigener Regie blieben erhalten.`:'Keine weiteren Sprechergrenzen in bearbeitbaren Blöcken gefunden.';});}
async function renderAllBlocks(){await task(async()=>{
 if(configDirty.value)await saveForm();let workspace=data.value;if(!workspace || workspace.stale)return;
 batchCancelRequested.value=false;
 const marked=new Set(batchSelection.value);
 const initiallyTargeted=workspace.blocks.filter(block=>!marked.size || marked.has(block.id));
 const confirmations=initiallyTargeted.filter(block=>block.reviewRequired && !!voiceForBlock(block)?.voiceId).map(block=>block.id);
 if(confirmations.length){await command({kind:'confirmAssignments',blockIds:confirmations});workspace=data.value;if(!workspace || workspace.stale)return;}
 const existing=await invoke<AudioTake[]>('list_document_audio',{documentId:props.documentId});
 const complete=new Set((Array.isArray(existing)?existing:[]).filter(take=>take.blockId && take.active && take.current && take.input?.scope!=='selection').map(take=>take.blockId));
 const targets=workspace.blocks.map((block,index)=>({block,index})).filter(({block})=>!marked.size || marked.has(block.id));
 const queue=targets.filter(({block})=>!block.excluded && block.text.trim() && !block.reviewRequired && !!voiceForBlock(block)?.voiceId && !complete.has(block.id));
 const skipped=targets.length-queue.length,targetLabel=marked.size?'markierten Blöcken':'Blöcken';
 if(!queue.length){message.value=`Keine offenen vertonbaren ${targetLabel}. ${skipped} bereits vertont, ausgeblendet oder ohne freigegebene Stimme.`;return;}
 batchProgress.value={done:0,total:queue.length,block:queue[0]!.index+1};
 let failed=false;
 for(const {block,index} of queue){
  if(batchCancelRequested.value)break;
  batchProgress.value={done:batchProgress.value.done,total:queue.length,block:index+1};
  try{
   const takeId=await invoke<string>('render_audio',{documentId:props.documentId,blockId:block.id,character:null,previewText:null,expectedGeneration:workspace.generation,expectedRevision:workspace.currentRevision});
   await invoke('activate_audio',{documentId:props.documentId,blockId:block.id,takeId});
   batchProgress.value={done:batchProgress.value.done+1,total:queue.length,block:index+1};
  }catch(error){failed=true;emit('error',`Batch-Vertonung bei Block ${index+1} gestoppt: ${String(error)}`);break;}
 }
 const completed=batchProgress.value.done,cancelled=batchCancelRequested.value && batchProgress.value.done<queue.length;
 batchProgress.value=null;batchCancelRequested.value=false;
 await loadTakes();
 message.value=`${completed} von ${queue.length} offenen ${targetLabel} vertont. ${skipped} bereits vertont, ausgeblendet oder ohne freigegebene Stimme.${cancelled?' Nach dem aktuellen Block gestoppt.':failed?' Fehler beim nächsten Block.':''}`;
});}
function cancelBatch(){batchCancelRequested.value=true;}
async function setExcluded(block:SpeechBlock){
 const willExclude=!block.excluded;
 await task(async()=>{if(configDirty.value)await saveForm();await command({kind:'setExcluded',blockId:block.id,excluded:willExclude});message.value=willExclude?'Block ist ausgeblendet und wird bei „Alle Blöcke vertonen“ übersprungen.':'Block wird wieder bei „Alle Blöcke vertonen“ berücksichtigt.';});
}
async function saveForm(force=false) {
 if(!selected.value || (!configDirty.value && !force)) return;
 const voiceChanged=JSON.stringify(form.value.voice)!==JSON.stringify(selected.value.voice ?? null);
 const operation:Record<string,unknown>={kind:'configure',blockId:selected.value.id,characterId:form.value.characterId || null,direction:form.value.direction,note:form.value.note,pace:form.value.pace,pauseMs:form.value.pauseMs,cues:form.value.cues,overrideCues:true};
 if(voiceChanged) Object.assign(operation,{voice:form.value.voice,overrideVoice:true});
 await command(operation);
}
async function choose(b:SpeechBlock,scroll=true) {
 if(working.value || characterOpen.value) return;
 if(b.id!==selectedId.value) await task(async()=>{if(configDirty.value) await saveForm();selectedId.value=b.id;fill();});
 await nextTick();if(scroll) scrollToBlock(b.id);
}
async function operate(operation:Record<string,unknown>,save=true) {await task(async()=>{if(save && configDirty.value) await saveForm();await command(operation);if(['split','paragraphs','sync'].includes(String(operation.kind)))await autoAssignSpeakers();message.value='Blockaufteilung gespeichert.';});}
async function splitSelected() {
 const b=selected.value;if(!b) return;
 const range={...selection.value};
 await operate({kind:'split',blockId:b.id,startByte:b.startByte+byteOffset(b.text,range.from),endByte:b.startByte+byteOffset(b.text,range.to)});
}
async function editText(block=selected.value) {if(!block)return;let ready=false;await task(async()=>{if(configDirty.value) await saveForm();ready=true;});if(ready) {await nextTick();emit('editText',{startByte:block.startByte,endByte:block.endByte});}}
onMounted(()=>{void task(async()=>{install(await invoke<BlockWorkspace>('get_block_workspace',{documentId:props.documentId}));await loadLibrary();await autoAssignSpeakers();});});
onUnmounted(()=>{readingObserver?.disconnect();if(viewportFrame)cancelAnimationFrame(viewportFrame);clearPlayer();emit('busy',false);});
</script>
<template>
 <section class="block-workspace" aria-label="Blöcke und Stimmen">
  <p v-if="!data" class="block-loading">Blockaufteilung wird geladen …</p>
  <template v-else>
   <div v-if="data.stale" class="block-stale" role="status"><strong>Die Lesefassung wurde geändert.</strong><p>Diese Blöcke zeigen noch Revision {{ data.revision }}. Übernimm die aktuelle Revision {{ data.currentRevision }} und prüfe danach die Zuordnungen. Block-Rückgängig beginnt mit der neuen Textfassung neu; frühere Blockschritte bleiben gespeichert.</p><button class="primary" :disabled="working" @click="operate({kind:'sync'},false)">Textänderungen übernehmen</button></div>
   <div class="blocks-toolbar"><button class="edit-current-text" :disabled="working || characterOpen" @click="editText()">Text bearbeiten ↗</button><span>{{ data.blocks.length }} Blöcke · {{ assigned }} mit Stimme · {{ data.blocks.filter(b=>b.excluded).length }} ausgeblendet<span v-if="batchSelection.length"> · {{ batchSelection.length }} markiert</span></span><button v-if="batchSelection.length" type="button" class="clear-block-selection" :disabled="working" @click="clearBatchSelection">Markierung aufheben</button><button v-if="data.blocks.some(b=>b.excluded)" type="button" :aria-pressed="showExcluded" @click="showExcluded=!showExcluded">{{ showExcluded?'Ausgeblendete verbergen':'Ausgeblendete zeigen' }}</button><button class="split-all-speakers" :disabled="working || data.stale || characterOpen" @click="splitAllSpeakers">Alle [Name] in Blöcke teilen</button><button :disabled="working || data.stale || characterOpen" @click="operate({kind:'paragraphs'})">An Absätzen teilen</button><button class="render-all-blocks" :disabled="working || data.stale || characterOpen" @click="renderAllBlocks">{{ batchButtonLabel }}</button><button v-if="batchProgress" class="cancel-batch" :disabled="batchCancelRequested" @click="cancelBatch">Nach aktuellem Block stoppen</button><button :disabled="working || configDirty || !data.canUndo || characterOpen" @click="operate({kind:'undo'},false)">↶ Blockschritt zurück</button><button :disabled="working || configDirty || !data.canRedo || characterOpen" @click="operate({kind:'redo'},false)">↷ Blockschritt wiederholen</button><button :disabled="working" @click="emit('characters')">Figuren & Stimmen ↗</button></div>
   <p v-if="batchProgress" class="batch-progress" role="status">Vertonung {{ batchProgress.done }} / {{ batchProgress.total }} · gerade Block {{ batchProgress.block }}. Bereits aktuelle Aufnahmen werden übersprungen.</p>
   <p v-if="message" class="block-message" role="status">{{ message }}</p>
   <div ref="columnsHost" class="blocks-columns" :style="{'--regie-width':`${regieWidth}px`}">
    <BookMap :blocks="data.blocks" :sections="structure" :section-kind="structureKind" :selected-id="selectedId" :visible="visibleRange" :notice="structureNotice" :disabled="working || characterOpen" @choose="choose($event)" @navigate="navigateBook" />
    <div class="block-reading-column">
     <article ref="readingColumn" class="block-detail block-text-stream" aria-label="Fortlaufender Text mit Blockgrenzen" :style="readingStyle" @scroll.passive="scheduleViewport" @contextmenu.capture="rejectCrossBlock">
      <section v-for="(b,index) in data.blocks" v-show="!b.excluded || showExcluded || b.id===selectedId" :key="b.id" :data-block-id="b.id" class="block-stream-entry" :class="{alternate:alternateBlocks.get(b.id),selected:b.id===selectedId,empty:!b.text.trim(),excluded:b.excluded}" :aria-label="`Block ${index+1}`">
       <header><label class="batch-block-select"><input type="checkbox" :checked="batchSelectionSet.has(b.id)" :disabled="working || data.stale || characterOpen" :aria-label="`Block ${index+1} für Vertonung markieren`" @change="toggleBatchSelection(b.id,($event.target as HTMLInputElement).checked)"><span>Markieren</span></label><button class="block-order" :disabled="working || characterOpen" :aria-pressed="b.id===selectedId" :title="`Block-ID: ${b.id}`" @click="choose(b,false)">Block {{ String(index+1).padStart(4,'0') }}</button><span v-if="b.reviewRequired">Zuordnung prüfen</span><span v-else-if="b.excluded">Ausgeblendet · Batch überspringt</span><button type="button" class="edit-block-text" :disabled="working || characterOpen" :aria-label="`Block ${index+1} in Textprüfung bearbeiten`" title="Diesen Block in Blatt 02 zeigen" @click="editText(b)">✎</button><button type="button" class="exclude-block" :disabled="working || data.stale || characterOpen" @click="setExcluded(b)">{{ b.excluded?'Wieder einblenden':'Ausblenden' }}</button></header>
       <AnnotatedEditor v-if="b.id===selectedId" ref="blockTextEditors" :document-id="b.id" :model-value="compactBlocks.get(b.id)?.text ?? b.text" :marks="[...cueMarks,...speakerMarks(b)]" :disabled="working || data.stale" :read-only="true" :can-split="!characterOpen" :can-render-selection="!characterOpen && !!selectedVoice?.voiceId && !b.reviewRequired" @split-selection="splitRange(b,$event)" @render-selection="renderRange(b,$event)" @selection="updateSelection(b,$event)" @mark="showCue" @error="emit('error',$event)" />
       <pre v-else-if="!speakerMarks(b).length" class="block-prose" @mouseup="activateText(b,$event)" @contextmenu="contextInactive(b,$event)">{{ compactBlocks.get(b.id)?.text ?? b.text }}</pre>
       <pre v-else class="block-prose" @mouseup="activateText(b,$event)" @contextmenu="contextInactive(b,$event)"><template v-for="(part,partIndex) in speakerParts(b)" :key="partIndex"><span v-if="part.unknown" class="unknown-figure" :title="`Figur „${part.name}“ in 03 Figuren & Stimmen anlegen`">{{ part.text }}</span><template v-else>{{ part.text }}</template></template></pre>
       <footer class="block-cast"><small v-if="b.characterId">Figur: {{ data.characters.find(c=>c.id===b.characterId)?.name }}</small><span>{{ voiceForBlock(b) ? voiceLabel(voiceForBlock(b)!) : 'Stimme offen' }}</span><span v-if="takeCounts.get(b.id)" class="block-audio-count" :title="`${takeCounts.get(b.id)} Aufnahmen`" :aria-label="`${takeCounts.get(b.id)} Aufnahmen`">♫{{ takeCounts.get(b.id)!>1 ? '+' : '' }}</span></footer>
      </section>
     </article>
    </div>
    <ResizeHandle v-model="regieWidth" :min="220" :max="regieMax" :reverse="true" label="Breite von Besetzung und Regie" />
    <aside class="block-settings">
     <div class="block-settings-scroll" v-if="selected">
      <div class="block-selection-summary"><span>Block {{ data.blocks.findIndex(b=>b.id===selectedId)+1 }}</span><span>{{ selected.text.trim().split(/\s+/u).filter(Boolean).length }} Wörter</span></div>
     <div class="block-split-actions"><button class="primary" :disabled="working || data.stale || characterOpen || !selected.text.length || (selection.from===selection.to && (selection.from===0 || selection.from===selected.text.length))" @click="splitSelected">{{ selection.from===selection.to ? 'Am Cursor teilen' : 'Auswahl als eigenen Block' }}</button><button :disabled="working || data.stale || characterOpen || selectedId===data.blocks[data.blocks.length-1]?.id" @click="operate({kind:'merge',blockId:selectedId})">Mit nächstem Block verbinden</button><small>Beim Verbinden werden die Figuren-Zuordnungen und Audiodateien beider Blöcke entfernt.</small></div>

      <span class="eyebrow">BESETZUNG & REGIE</span>
      <div v-if="!editingBlock" class="compact-block-assignment">
       <label for="block-character-quick">Figur</label><select id="block-character-quick" v-model="form.characterId" :disabled="working || data.stale" @change="chooseCompactCharacter"><option value="">Figur wählen …</option><option v-for="c in data.characters" :key="c.id" :value="c.id">{{ c.name }}</option></select>
       <strong v-if="selectedVoice">{{ voiceLabel(selectedVoice) }}</strong>
       <button v-if="form.characterId || selected.voice || selected.reviewRequired || form.direction || form.note" type="button" class="edit-block-assignment" :disabled="working" @click="editingBlock=true">Block ändern</button>
      </div>
      <form v-else @submit.prevent="task(async()=>{await saveForm(true);message='Zuordnung gespeichert.';})">
       <label for="block-character">Figur / Rolle (optional)</label><select id="block-character" v-model="form.characterId" :disabled="working || data.stale" @change="chooseCharacter"><option value="">Keine Figur zugeordnet</option><option v-for="c in data.characters" :key="c.id" :value="c.id">{{ c.name }}</option></select>
       <label for="block-direction">Konfiguration nur für diesen Block</label><textarea id="block-direction" v-model="form.direction" maxlength="500" :disabled="working || data.stale" :placeholder="selectedCharacter?.direction ? 'Leer lassen: Anweisung der Figur verwenden' : 'Zum Beispiel ruhiger sprechen …'" /><small v-if="selectedCharacter?.direction">Figurenvorgabe: {{ selectedCharacter.direction }} · Eine eigene Anweisung ersetzt sie nur in diesem Block.</small><button v-if="selectedCharacter?.direction && !form.direction" type="button" :disabled="working || data.stale" @click="form.direction=selectedCharacter.direction || ''">Figurenvorgabe für diesen Block bearbeiten</button><label for="block-pace">Geschwindigkeit (×)</label><input id="block-pace" v-model.number="form.pace" type="number" min="0.5" max="2" step="0.05" :disabled="working || data.stale"><label for="block-pause">Pause nach dem Block (Millisekunden)</label><input id="block-pause" v-model.number="form.pauseMs" type="number" min="0" max="10000" step="100" :disabled="working || data.stale">
       <p v-if="selectedVoice?.description" class="voice-capabilities">{{ selectedVoice.description }}</p>
       <div class="block-cues"><label for="block-cue">Audio-Tag an der markierten Textstelle</label><select id="block-cue" v-model="tagChoice" :disabled="working || data.stale || !audioTags.length"><option value="">Tag wählen …</option><option v-for="tag in audioTags" :key="tag" :value="tag">{{ tag }}</option></select><button type="button" :disabled="working || data.stale || !tagChoice || !selectedVoice || selection.from!==selection.to" @click="addCue">Tag am Cursor setzen</button><small v-if="!audioTags.length">Für dieses Modell sind keine Tags hinterlegt. Trage unterstützte Befehle in den TTS-Einstellungen ein.</small><small v-else>◆ markiert den Tag im Text. Der Lesetext bleibt unverändert.</small><ul v-if="form.cues.length"><li v-for="(cue,index) in form.cues" :key="index"><code>{{ cueDescription(cue) }}</code> <button type="button" :disabled="working" @click="removeCue(index)">Entfernen</button></li></ul></div>
       <p v-if="selected.reviewRequired" class="anchor-warning">Text geändert. Prüfe Stimme und Regie; Speichern bestätigt die Zuordnung.</p><button class="primary" :disabled="working || data.stale">{{ configDirty ? 'Zuordnung speichern' : 'Zuordnung bestätigen' }}</button><button type="button" :disabled="working" @click="fill">{{ configDirty ? 'Änderungen verwerfen' : 'Fertig' }}</button><p v-if="configDirty" role="status">Ungespeicherte Zuordnung. Vor Bereichswechsel speichern oder verwerfen.</p>
      </form>
      <div v-if="editingBlock || form.note || audioUrl" ref="audioInfo" class="block-info"><template v-if="editingBlock"><label for="block-note">Info zum Block · für Autor und Vertonung</label><textarea id="block-note" v-model="form.note" maxlength="5000" rows="4" :disabled="working || data.stale" placeholder="Hinweise zur Szene, gewünschte Geräusche, offene Änderungen …" @blur="task(async()=>{if(configDirty)await saveForm();})"></textarea><small>{{ form.note.length }}/5000 Zeichen · im Projekt gespeichert</small></template><p v-else-if="form.note">{{ form.note }}</p><div v-if="audioUrl" class="audio-player"><strong>{{ audioLabel }}</strong><audio ref="audioPlayer" :key="audioUrl" :src="audioUrl" controls preload="metadata" aria-label="Audio abspielen" @error="emit('error','Audio kann nicht abgespielt werden. Bitte Aufnahme erneut laden.')" /><button v-if="playingTake" :disabled="working" @click="exportTake(playingTake)">Diese Aufnahme exportieren</button></div></div>
      <div v-if="selectedVoice && !characterOpen" class="block-audio-note"><div class="block-voice-listen"><button v-if="selectedSamples[0]" type="button" class="listen-library-sample" :disabled="working" @click="listenVoiceSample(selectedSamples[0])">Stimmen-Hörprobe anhören</button></div><h3>Diesen Block vertonen</h3><p v-if="editingBlock">Sendet den ausgewählten Block mit seiner Stimme an den Anbieter.</p><button class="primary render-block" :disabled="working || data.stale || !selectedVoice.voiceId || !selected.text.trim()" @click="renderBlock(false)">Block vertonen{{ configDirty ? ' & Zuordnung speichern' : '' }}</button></div>
     </div>
     <div v-if="selected && (takes.length || allTakes.length)" class="block-take-dock"><strong>Erstellte Aufnahmen</strong><ul class="audio-takes" v-if="takes.length"><li v-for="take in takes" :key="take.id" class="audio-take" tabindex="0"><TakeDetails :take="take" /><strong>{{ take.input?.scope==='selection'?'Auswahl':'Block' }} · {{ take.active ? 'Aktiv' : take.current ? 'Aktuell' : 'Ältere Variante' }} · {{ take.voiceId }}</strong><small>{{ new Date(take.createdAt).toLocaleString('de-DE') }} · {{ (take.durationMs/1000).toFixed(1) }} s</small><div class="take-actions"><button :disabled="working" @click="task(()=>listen(take.id,`Blockaufnahme · ${take.voiceId}`))">▶ Anhören</button><button v-if="take.input?.scope!=='selection'" :disabled="working || take.active" :aria-pressed="take.active" @click="activateTake(take)">{{ take.active ? '✓ Aktiv' : 'Aktiv setzen' }}</button><details><summary>Mehr</summary><button :disabled="working" @click="exportTake(take.id)">WAV exportieren</button><button v-if="take.originalFormat" :disabled="working" @click="exportOriginal(take)">{{ take.originalFormat.toUpperCase() }} vom Anbieter</button><button :disabled="working" @click="deleteTake(take)">Aufnahme löschen</button></details></div></li></ul><details v-if="allTakes.length" class="document-audio-history"><summary>Alle Aufnahmen dieses Dokuments ({{ allTakes.length }})</summary><p>Auch Aufnahmen früherer oder zusammengeführter Blöcke bleiben hier erreichbar.</p><ul class="audio-takes"><li v-for="take in allTakes" :key="take.id" class="audio-take" tabindex="0"><TakeDetails :take="take" /><strong>{{ take.voiceId }} · {{ take.input?.scope==='selection'?'Auswahl':take.blockId?'Block':'Hörprobe' }}</strong><small>{{ new Date(take.createdAt).toLocaleString('de-DE') }}</small><button :disabled="working" @click="task(()=>listen(take.id,`Aufnahme · ${take.voiceId}`))">Anhören</button><button :disabled="working" @click="exportTake(take.id)">WAV exportieren</button><button :disabled="working" @click="deleteTake(take)">Löschen</button></li></ul></details></div>
    </aside>
   </div>
  </template>
 </section>
</template>
