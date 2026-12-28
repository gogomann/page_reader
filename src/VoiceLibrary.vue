<script setup lang="ts">
import {computed,onMounted,onUnmounted,ref,watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import type {LibraryVoice,VoiceLibrary,VoiceSample} from './types';
import {ages,genders,voiceLabel,sampleDate} from './voiceInfo';
const props=defineProps<{profileId:string;defaultVoiceId:string;disabled:boolean;availableVoiceIds?:string[]}>();
const emit=defineEmits<{pending:[value:boolean]}>();
const library=ref<VoiceLibrary>({sampleText:'',voices:[],samples:[],presets:[]});
const voiceId=ref(props.defaultVoiceId),entry=ref<LibraryVoice|null>(null),original=ref('');
const text=ref(''),working=ref(false),error=ref(''),message=ref(''),url=ref(''),playing=ref<VoiceSample|null>(null);
const voices=computed(()=>library.value.voices.filter(v=>v.profileId===props.profileId && v.available!==false && (!props.availableVoiceIds || props.availableVoiceIds.includes(v.voiceId))));
const samples=computed(()=>library.value.samples.filter(s=>s.profileId===props.profileId && s.voiceId===voiceId.value).slice().reverse());
const dirty=computed(()=>Boolean(entry.value && JSON.stringify(entry.value)!==original.value));
const textDirty=computed(()=>text.value!==library.value.sampleText);
watch(()=>working.value || dirty.value || textDirty.value,v=>emit('pending',v),{immediate:true});
function clearPlayer() {if(url.value) URL.revokeObjectURL(url.value);url.value='';playing.value=null;}
function choose() {clearPlayer();const saved=voices.value.find(v=>v.voiceId===voiceId.value);entry.value=saved?{...saved}:{profileId:props.profileId,voiceId:voiceId.value,providerName:voiceId.value,name:'',age:'',gender:'',description:''};original.value=JSON.stringify(entry.value);}
watch(voiceId,choose);
watch(()=>props.defaultVoiceId,id=>{if(!dirty.value) voiceId.value=id;});
async function reload() {const next=await invoke<VoiceLibrary>('get_voice_library');if(!next || !Array.isArray(next.voices)) return;const changed=textDirty.value;library.value=next;if(!changed || !text.value) text.value=next.sampleText;if(!dirty.value) choose();}
async function task(fn:()=>Promise<void>) {if(working.value || props.disabled) return;working.value=true;error.value='';message.value='';try {await fn();} catch(e) {error.value=String(e);} finally {working.value=false;}}
async function persist() {if(!entry.value || !voiceId.value.trim()) throw new Error('Zuerst eine Stimme auswählen oder ihre Voice-ID eintragen.');library.value=await invoke<VoiceLibrary>('save_voice_info',{voice:{...entry.value,voiceId:voiceId.value}});original.value=JSON.stringify(entry.value);if(textDirty.value) library.value=await invoke<VoiceLibrary>('save_voice_sample_text',{text:text.value});}
async function saveInfo() {await task(async()=>{await persist();message.value='Stimmenbeschreibung zentral gespeichert.';});}
async function listen(sample:VoiceSample) {const bytes=await invoke<ArrayBuffer>('read_voice_sample',{sampleId:sample.id});clearPlayer();url.value=URL.createObjectURL(new Blob([bytes],{type:'audio/wav'}));playing.value=sample;}
async function deleteSample(sample:VoiceSample){if(!window.confirm('Diese Hörprobe und ihre Audiodateien endgültig löschen?'))return;await task(async()=>{library.value=await invoke('delete_voice_sample',{sampleId:sample.id});if(playing.value?.id===sample.id)clearPlayer();message.value='Hörprobe gelöscht.';});}
async function render() {await task(async()=>{if(dirty.value) await persist();library.value=await invoke<VoiceLibrary>('render_voice_sample',{profileId:props.profileId,voiceId:voiceId.value.trim(),text:text.value});const sample=samples.value[0];if(sample) await listen(sample);message.value='Hörprobe gespeichert. Jetzt kannst du die Stimme anhören und beschreiben.';});}
function discard() {text.value=library.value.sampleText;choose();}
async function flush() {if(working.value) throw new Error('Hörprobe oder Stimme wird noch verarbeitet.');if(dirty.value) await persist();else if(textDirty.value) library.value=await invoke<VoiceLibrary>('save_voice_sample_text',{text:text.value});}
onMounted(()=>{choose();void reload().catch(e=>error.value=String(e));});onUnmounted(clearPlayer);
defineExpose({reload,flush});
</script>
<template>
 <section class="provider-voice-library" aria-label="Stimmenbibliothek dieses Anbieters">
  <div class="voice-library-heading"><h3>Stimmen anhören & beschreiben</h3><small>Für alle Projekte verfügbar</small></div>
  <p>Stimmen beim Anbieter laden oder eine Voice-ID eintragen. Alter und Geschlecht beschreibst du nach dem Anhören selbst.</p>
  <label for="library-voice-choice">Stimme auswählen</label><select id="library-voice-choice" v-model="voiceId" :disabled="disabled || working || dirty"><option v-if="!voices.some(v=>v.voiceId===voiceId)" :value="voiceId">{{ voiceId || 'Voice-ID eintragen' }}</option><option v-for="v in voices" :key="v.voiceId" :value="v.voiceId">{{ voiceLabel(v) }}</option></select>
  <label for="library-voice-id">Voice-ID</label><input id="library-voice-id" v-model="voiceId" @change="voiceId=voiceId.trim()" maxlength="200" :disabled="disabled || working || dirty"><button type="button" :disabled="disabled || working || dirty" @click="voiceId=''">Weitere Voice-ID eintragen</button>
  <label for="library-sample-text">Kurzer Probetext für alle Stimmen</label><textarea id="library-sample-text" v-model="text" maxlength="1000" :disabled="disabled || working" rows="3" />
  <button type="button" class="primary library-render-sample" :disabled="disabled || working || !voiceId.trim() || !text.trim()" @click="render">{{ working ? 'Bitte warten …' : 'Hörprobe erzeugen' }}</button>
  <small>Sendet nur diesen Probetext an den gewählten Anbieter. Hörproben bleiben pro Stimme mit Modell, Format und Text gespeichert.</small>
  <div v-if="url && playing" class="voice-library-player"><audio :key="url" :src="url" controls preload="metadata" aria-label="Stimmen-Hörprobe abspielen" @error="error='Hörprobe kann nicht abgespielt werden.'" /><small>{{ playing.input.model }} · {{ playing.originalFormat.toUpperCase() }}</small></div>
  <details v-if="samples.length" class="voice-sample-history"><summary>Gespeicherte Hörproben ({{ samples.length }})</summary><ul><li v-for="sample in samples" :key="sample.id"><button type="button" :disabled="disabled || working" @click="task(()=>listen(sample))">Anhören · {{ sample.input.model }}</button><button type="button" :disabled="disabled || working" @click="deleteSample(sample)">Löschen</button><small>{{ sampleDate(sample.createdAt) }} · {{ (sample.durationMs/1000).toFixed(1) }} s · {{ sample.originalFormat.toUpperCase() }}</small><details><summary>Probetext & Einstellungen</summary><p>{{ sample.input.text }}</p><small>{{ sample.input.profileName }} · {{ sample.input.model }} · {{ sample.voiceId }} · {{ sample.input.baseUrl }}</small></details></li></ul></details>
  <fieldset v-if="entry" :disabled="disabled || working" class="voice-description-fields"><legend>Diese Stimme beschreiben</legend><label for="library-voice-name">Name der Stimme</label><input id="library-voice-name" v-model="entry.name" maxlength="100" :placeholder="entry.providerName || voiceId"><div class="voice-demographics"><div><label for="library-voice-age">Altersgruppe</label><select id="library-voice-age" v-model="entry.age"><option v-for="(label,value) in ages" :key="value" :value="value">{{ label }}</option></select></div><div><label for="library-voice-gender">Geschlecht</label><select id="library-voice-gender" v-model="entry.gender"><option v-for="(label,value) in genders" :key="value" :value="value">{{ label }}</option></select></div></div><label for="library-voice-description">Beschreibung & Fähigkeiten</label><textarea id="library-voice-description" v-model="entry.description" maxlength="3000" rows="5" placeholder="Klang, Akzent, Emotionen, Erzählweise, geeignete Rollen …" /><div class="profile-actions"><button type="button" :disabled="!voiceId.trim()" @click="saveInfo">Stimme & Probetext speichern</button><button type="button" v-if="dirty || textDirty" @click="discard">Änderungen verwerfen</button></div></fieldset>
  <p v-if="error" role="alert" class="failure-message">{{ error }}</p><p v-if="message" role="status" class="success-message">{{ message }}</p>
 </section>
</template>
