<script setup lang="ts">
import {computed,onMounted,ref,watch,onUnmounted} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import type {CharacterVoice,Settings,VoiceLibrary} from './types';
const props=defineProps<{documentId:string;settings:Settings}>();
const emit=defineEmits<{error:[value:unknown];settings:[];busy:[value:boolean]}>();
const characters=ref<CharacterVoice[]|null>(null),library=ref<VoiceLibrary|null>(null);
const draft=ref<CharacterVoice>({id:'',name:'',provider:'',model:'',voiceId:'',direction:'',pace:1,pauseMs:0});
const working=ref(false),loading=ref(true),editorOpen=ref(false),message=ref(''),error=ref('');
const original=ref('');
const dirty=computed(()=>editorOpen.value && JSON.stringify(draft.value)!==original.value);
watch(()=>dirty.value || working.value,value=>emit('busy',value),{immediate:true});
const profiles=computed(()=>props.settings.ttsProfiles ?? []);
const profile=computed(()=>[...profiles.value,...(props.settings.archivedTtsProfiles ?? [])].find(p=>`profile:${p.id}`===draft.value.provider));
const directionUnsupported=computed(()=>{if(profile.value?.adapter==='elevenlabs' || profile.value?.adapter==='omnivoice')return true;try{return new URL(profile.value?.baseUrl ?? '').hostname==='api.openai.com' && draft.value.model.startsWith('tts-1');}catch{return false;}});
const allPresets=computed(()=>library.value?.presets ?? []);
const prepared=computed(()=>allPresets.value.filter(v=>profiles.value.some(p=>p.id===v.profileId)));
const chosenVoice=ref('');
const voiceProvider=ref('');
const providerOptions=computed(()=>profiles.value.filter(p=>prepared.value.some(v=>v.profileId===p.id)));
const providerVoices=computed(()=>prepared.value.filter(v=>!voiceProvider.value || v.profileId===voiceProvider.value));
const scriptLines=ref<{speaker:string;text:string;skip?:boolean}[]>([]);
const spokenLines=computed(()=>{const saved=characters.value?.find(c=>c.id===draft.value.id);if(!saved)return[];const key=nameKey(saved.name);return scriptLines.value.filter(b=>!b.skip && nameKey(b.speaker)===key);});
const tags=computed(()=>{
 const configured=profile.value?.tags ?? [];
 const breaks=profile.value?.adapter==='elevenlabs' && /^(eleven_multilingual_v2|eleven_flash_v2)/u.test(draft.value.model) ? ['<break time="1.0s" />'] : [];
 return [...new Set([...breaks,...configured])].filter(tag=>!/^\[[\s\S]*\]$/u.test(tag.trim()));
});
// Nur Figuren aus dem Figuren-Skript anzeigen; ohne Skript alle. Gelöscht wird nichts.
const scriptNames=ref<Set<string>|null>(null),addedIds=ref<string[]>([]);
const nameKey=(name:string)=>name.replace(/\?$/u,'').trim().toLocaleLowerCase('de-DE');
const listed=computed(()=>characters.value?.filter(c=>!scriptNames.value || scriptNames.value.has(nameKey(c.name)) || addedIds.value.includes(c.id)));
async function loadScriptNames(){try{const state=await invoke<{blocks?:{speaker:string;text:string;skip?:boolean}[]}>('get_figure_script',{documentId:props.documentId});scriptLines.value=state?.blocks ?? [];scriptNames.value=state?.blocks?.length?new Set(state.blocks.filter(b=>!b.skip).map(b=>nameKey(b.speaker))):null;}catch{scriptNames.value=null;}}
function select(character?:CharacterVoice) {draft.value=character?{...character,direction:character.direction ?? '',pace:character.pace ?? 1,pauseMs:character.pauseMs ?? 0}:{id:'',name:'',provider:'',model:'',voiceId:'',direction:'',voicePresetId:null,pace:1,pauseMs:0};chosenVoice.value=character?character.voicePresetId ?? allPresets.value.find(v=>`profile:${v.profileId}`===character.provider && v.voiceId===character.voiceId && v.instruction===character.direction)?.id ?? '':'';const own=profiles.value.find(p=>`profile:${p.id}`===draft.value.provider);if(own)voiceProvider.value=own.id;original.value=JSON.stringify(draft.value);editorOpen.value=true;message.value='';error.value='';}
function discard(){const saved=characters.value?.find(c=>c.id===draft.value.id);if(saved)select(saved);else{editorOpen.value=false;message.value='';error.value='';}}
function chooseVoice(){const v=prepared.value.find(v=>v.id===chosenVoice.value);if(!v)return;const p=profiles.value.find(p=>p.id===v.profileId);if(!p)return;draft.value.provider=`profile:${p.id}`;draft.value.model=p.model;draft.value.voiceId=v.voiceId;draft.value.direction=v.instruction;draft.value.voicePresetId=v.id;}
async function load() {loading.value=true;error.value='';try{await loadScriptNames();characters.value=await invoke<CharacterVoice[]>('get_project_characters',{documentId:props.documentId});try{library.value=await invoke<VoiceLibrary>('get_voice_library');}catch(e){error.value=`Vorbereitete Stimmen konnten nicht geladen werden: ${String(e)}`;}}catch(e){error.value=`Figuren konnten nicht geladen werden: ${String(e)}`;emit('error',e);}finally{loading.value=false;}}
async function save() {if(working.value || !editorOpen.value || !draft.value.name.trim()) return;working.value=true;message.value='';error.value='';try {const previous=new Set(characters.value?.map(c=>c.id));characters.value=await invoke<CharacterVoice[]>('save_project_character',{documentId:props.documentId,character:draft.value});const saved=characters.value.find(c=>c.id===draft.value.id || !previous.has(c.id));if(saved){if(!previous.has(saved.id))addedIds.value.push(saved.id);select(saved);}message.value='Figur gespeichert.';} catch(e) {error.value=`Figur konnte nicht gespeichert werden: ${String(e)}`;emit('error',e);} finally {working.value=false;}}
function flushPending() {if(dirty.value || working.value) throw new Error('Figurenentwurf noch offen. Bitte speichern oder Änderungen verwerfen.');}
defineExpose({flushPending});
onMounted(()=>{void load();});
onUnmounted(()=>emit('busy',false));
</script>
<template>
 <section class="character-workspace" aria-label="Figuren und Stimmen">
  <header class="blocks-heading"><div><h1>Figuren & Stimmen</h1><span>Rollen und ihre Stimmen für dieses Projekt</span></div><button type="button" :disabled="working || dirty" @click="emit('settings')">TTS-Einstellungen öffnen</button></header>
  <div class="character-layout">
   <aside class="character-list"><h2>Figuren</h2><button type="button" :disabled="working || loading || !characters || dirty" @click="select()">＋ Neue Figur</button><small v-if="dirty">Bitte Änderungen speichern oder verwerfen, bevor du eine andere Figur öffnest.</small><button v-for="item in listed" :key="item.id" type="button" :class="{active:editorOpen && item.id===draft.id}" :disabled="working || dirty" @click="select(item)"><strong>{{ item.name }}</strong><small>{{ allPresets.find(v=>v.id===item.voicePresetId)?.name || allPresets.find(v=>`profile:${v.profileId}`===item.provider && v.voiceId===item.voiceId && v.instruction===item.direction)?.name || item.voiceId || 'Stimme offen' }}</small></button><button v-if="!characters && !loading" type="button" @click="load">Figuren erneut laden</button></aside>
   <div v-if="!editorOpen" class="character-empty">{{ loading?'Figuren werden geladen …':'Wähle eine Figur links oder lege eine neue an.' }}</div>
   <form v-else class="character-editor" @submit.prevent="save"><h2>{{ draft.id?'Figur bearbeiten':'Figur anlegen' }}</h2><p>Diese Stimme wird für jeden Block dieser Figur verwendet, solange du dort keine eigene Stimme auswählst. Du kannst eine Figur auch zunächst ohne Stimme speichern.</p>
    <label for="figure-name">Name / Rolle (Pflichtfeld)</label><input id="figure-name" v-model="draft.name" required maxlength="100" :disabled="working" placeholder="Zum Beispiel Erzählerin oder Anna" :aria-describedby="!draft.name.trim()?'figure-name-required':undefined">
    <label for="figure-provider">Anbieter</label><select id="figure-provider" v-model="voiceProvider" :disabled="working"><option value="">Alle Anbieter</option><option v-for="p in providerOptions" :key="p.id" :value="p.id">{{ p.name }}</option></select>
    <label for="figure-voice">Vorbereitete Voice</label><select id="figure-voice" v-model="chosenVoice" :disabled="working" @change="chooseVoice"><option value="">Persönlichkeit wählen …</option><option v-for="voice in providerVoices" :key="voice.id" :value="voice.id">{{ voice.name }} · {{ voice.gender || 'offen' }} · {{ voice.age || 'offen' }}</option><option v-if="chosenVoice && prepared.some(v=>v.id===chosenVoice) && !providerVoices.some(v=>v.id===chosenVoice)" :value="chosenVoice" disabled>{{ prepared.find(v=>v.id===chosenVoice)?.name }} · anderer Anbieter</option><option v-if="chosenVoice && !prepared.some(v=>v.id===chosenVoice)" :value="chosenVoice" disabled>{{ allPresets.find(v=>v.id===chosenVoice)?.name || draft.voiceId }} · archiviert</option><option v-if="draft.id && !chosenVoice && draft.voiceId" value="">Bisherige Figur-Stimme · {{ draft.voiceId }}</option></select><small v-if="!prepared.length">Lege zuerst im Voice-Tab eine vorbereitete Stimme an.</small>
    <label for="figure-direction">Anweisung für diese Figur in diesem Buch</label><textarea id="figure-direction" v-model="draft.direction" maxlength="500" :disabled="working" placeholder="Zum Beispiel warm und ruhig sprechen …" /><small>Die Standard-Anweisung der Voice wurde übernommen und kann für diese Figur angepasst werden. Eine Anweisung im Block ersetzt sie nur dort.</small><small v-if="draft.direction && directionUnsupported">Dieses Modell unterstützt in der aktuellen TTS-Anbindung keine freie Regieanweisung.</small>
    <div class="figure-block-defaults"><label for="figure-pace">Standard-Geschwindigkeit (×)</label><input id="figure-pace" v-model.number="draft.pace" type="number" min="0.5" max="2" step="0.05" :disabled="working"><label for="figure-pause">Standard-Pause nach dem Block (Millisekunden)</label><input id="figure-pause" v-model.number="draft.pauseMs" type="number" min="0" max="10000" step="100" :disabled="working"><small>Diese Vorgaben werden bei einer neuen Figuren-Zuordnung in den Block kopiert. Danach kannst du beide Werte in Blatt 04 nur für diesen Block ändern.</small></div>
    <div class="figure-actions"><button class="primary" :disabled="working || !draft.name.trim()">Figur speichern</button><button type="button" :disabled="working" @click="discard">{{ dirty?'Änderungen verwerfen':'Schließen' }}</button><small v-if="!draft.name.trim()" id="figure-name-required">Bitte gib einen Namen für die Figur ein.</small></div><p v-if="message" role="status">{{ message }}</p>
    <div class="figure-tags"><h3>Audio-Tags dieses Anbieters</h3><p v-if="tags.length">Diese Tags kannst du im Block an einer Textstelle markieren. Sie werden beim Vertonen an das gewählte Modell übergeben.</p><p v-else>Für dieses Modell sind keine Audio-Tags hinterlegt. Ergänze bestätigte Befehle in den TTS-Einstellungen.</p><div><code v-for="tag in tags" :key="tag">{{ tag }}</code></div></div>
   </form>
   <aside v-if="editorOpen" class="character-lines" aria-label="Textstellen dieser Figur"><h2>Textstellen ({{ spokenLines.length }})</h2><p v-for="(line,index) in spokenLines" :key="index">{{ line.text.trim() }}</p><small v-if="!spokenLines.length">Im Figuren-Skript gibt es noch keine Textstelle für diese Figur.</small></aside>
   <p v-if="error" role="alert" class="failure-message character-error">{{ error }}</p>
  </div>
 </section>
</template>
