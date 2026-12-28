<script setup lang="ts">
import TtsProfiles from './TtsProfiles.vue';
import VoiceProfiles from './VoiceProfiles.vue';
import { computed, onUnmounted, ref, watch } from 'vue';
import { colorGroups, palette, themeVariables, validColor } from './themeColors';
import { llmPresets, ttsPresets, themes, presetFor } from './providerPresets';
import { invoke } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import type { Settings, ThemePalette, LlmProfile } from './types';
const props = defineProps<{ settings: Settings; initialTab?:string }>();
const emit = defineEmits<{ close: []; saved: [settings: Settings]; preview: [settings: Settings] }>();
const copy = <T,>(value:T):T => JSON.parse(JSON.stringify(value)) as T;
const form = ref({ ...props.settings, themeColors: copy(props.settings.themeColors ?? {}) as NonNullable<Settings['themeColors']>, themeVersions: copy(props.settings.themeVersions ?? []), llmProfiles: copy(props.settings.llmProfiles ?? (props.settings.baseUrl ? [{id:'legacy-llm',name:props.settings.providerName,baseUrl:props.settings.baseUrl,model:props.settings.model,hasKey:props.settings.hasApiKey}] : [])), activeLlmProfileId: props.settings.activeLlmProfileId ?? (props.settings.baseUrl ? 'legacy-llm' : ''), theme: props.settings.theme ?? 'paper', fontFamily: props.settings.fontFamily ?? 'serif', tts: { providerName: '', baseUrl: '', model: '', voiceId: '', ...props.settings.tts } });
const tab = ref(props.initialTab ?? 'overview');
const profileEditor=ref<InstanceType<typeof TtsProfiles>|null>(null),profileDirty=ref(false);
const voiceEditor=ref<InstanceType<typeof VoiceProfiles>|null>(null),voiceDirty=ref(false);
function profileUpdated(saved:Settings) {const tts=saved.tts ?? form.value.tts;form.value.ttsProfiles=saved.ttsProfiles;form.value.archivedTtsProfiles=saved.archivedTtsProfiles;form.value.tts=tts;form.value.hasTtsApiKey=saved.hasTtsApiKey;form.value.hasApiKey=saved.hasApiKey;emit('saved',{...props.settings,ttsProfiles:saved.ttsProfiles,archivedTtsProfiles:saved.archivedTtsProfiles,tts,hasTtsApiKey:saved.hasTtsApiKey,hasApiKey:saved.hasApiKey});}
const tabs = [{ id: 'overview', name: 'Übersicht' }, { id: 'llm', name: 'LLM' }, { id: 'themes', name: 'Themes' }, { id: 'tts', name: 'TTS' }, { id: 'voice', name: 'Voice' }];
const providerId = ref(presetFor(form.value.baseUrl).id);
const ttsProviderId = ref(presetFor(form.value.tts.baseUrl, ttsPresets).id);
const provider = computed(() => llmPresets.find(p => p.id === providerId.value)!);
const previewTheme = computed(() => themes.find(t => t.id === form.value.theme) ?? form.value.themeVersions.find(v=>v.id===form.value.theme) ?? themes[0]);
const allThemes=computed(()=>[...themes,...form.value.themeVersions.map(v=>({id:v.id,name:v.name,description:`Variante von ${themes.find(t=>t.id===v.baseTheme)?.name ?? 'Papier'}`}))]);
const activeVersion=computed(()=>form.value.themeVersions.find(v=>v.id===form.value.theme));
function themePreviewColors(id:string) {return palette({...form.value,theme:id});}
function addTheme() {const id=crypto.randomUUID();const base=form.value.themeVersions.find(v=>v.id===form.value.theme)?.baseTheme ?? form.value.theme;form.value.themeColors[id]={...colors.value};form.value.themeVersions.push({id,name:`${previewTheme.value.name} · Variante ${form.value.themeVersions.length+1}`,baseTheme:base});form.value.theme=id;}
function deleteTheme() {const id=form.value.theme;const version=activeVersion.value;if(!version)return;form.value.theme=version.baseTheme;form.value.themeVersions=form.value.themeVersions.filter(v=>v.id!==id);delete form.value.themeColors[id];}
const activeLlm=computed(()=>form.value.llmProfiles.find(p=>p.id===form.value.activeLlmProfileId));
function syncLlm() {let p=activeLlm.value;if(!p && form.value.baseUrl.trim()){p={id:crypto.randomUUID(),name:form.value.providerName || 'Eigener Anbieter',baseUrl:form.value.baseUrl,model:form.value.model,hasKey:false};form.value.llmProfiles.push(p);form.value.activeLlmProfileId=p.id;}if(p){p.name=form.value.providerName;p.baseUrl=form.value.baseUrl;p.model=form.value.model;}}
function chooseLlm(p:LlmProfile) {if(apiKey.value)return;syncLlm();form.value.activeLlmProfileId=p.id;form.value.providerName=p.name;form.value.baseUrl=p.baseUrl;form.value.model=p.model;form.value.hasApiKey=Boolean(p.hasKey);providerId.value=presetFor(p.baseUrl).id;models.value=[];failure.value='';message.value='';}
function addLlm() {if(apiKey.value)return;syncLlm();const p:LlmProfile={id:crypto.randomUUID(),name:'Neuer LLM-Anbieter',baseUrl:'https://api.openai.com/v1',model:'',hasKey:false};form.value.llmProfiles.push(p);chooseLlm(p);}
async function deleteLlm() {const p=activeLlm.value;if(!p)return;if(!window.confirm(`LLM-Profil „${p.name}“ entfernen? Gespeicherte Textänderungen bleiben erhalten.`))return;working.value=true;failure.value='';try{if(props.settings.llmProfiles?.some(old=>old.id===p.id) || p.id==='legacy-llm'){await persist();const saved=await invoke<Settings>('remove_llm_profile',{profileId:p.id});applySaved(saved);emit('saved',saved);}else{form.value.llmProfiles=form.value.llmProfiles.filter(old=>old.id!==p.id);const next=form.value.llmProfiles[0];if(next)chooseLlm(next);else{form.value.activeLlmProfileId='';form.value.providerName='';form.value.baseUrl='';form.value.model='';form.value.hasApiKey=false;}}}catch(e){failure.value=String(e);}finally{working.value=false;}}
const colors=computed(()=>palette(form.value));
const colorError=computed(()=>Object.values(form.value.themeColors).some(profile=>Object.values(profile).some(value=>typeof value!=='string' || !validColor(value))));
function setColor(key:keyof ThemePalette,value:string) {form.value.themeColors[form.value.theme]={...form.value.themeColors[form.value.theme],[key]:value};}
function resetColors() {delete form.value.themeColors[form.value.theme];}
watch(()=>[form.value.theme,form.value.themeColors,form.value.fontSize,form.value.fontFamily,form.value.lineHeight],()=>emit('preview',{...form.value}),{deep:true,immediate:true});
const ttsKey = ref('');
const removeTtsKey = ref(false);
function tabKey(event: KeyboardEvent, index: number) {
  const delta = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
  if (!delta && event.key !== 'Home' && event.key !== 'End') return;
  event.preventDefault(); const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + delta + tabs.length) % tabs.length;
  tab.value = tabs[next]!.id; (event.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLButtonElement>('button')[next]?.focus();
}
async function selectProvider(kind: 'llm' | 'tts', id: string) {
  const preset = (kind === 'llm' ? llmPresets : ttsPresets).find(p => p.id === id)!;
  if (kind === 'llm') { providerId.value = id; form.value.providerName = preset.name; form.value.baseUrl = preset.baseUrl; form.value.model = preset.model; form.value.hasApiKey = false; removeKey.value = false; models.value = []; }
  else { ttsProviderId.value = id; form.value.tts = { providerName: preset.name, baseUrl: preset.baseUrl, model: preset.model, voiceId: preset.voice ?? '' }; form.value.hasTtsApiKey = false; removeTtsKey.value = false; }
  message.value = ''; failure.value = ''; working.value = true;
  try {
    const exists = await invoke<boolean>('key_status', { baseUrl: preset.baseUrl, kind, profileId: kind==='llm' && form.value.activeLlmProfileId!=='legacy-llm' ? form.value.activeLlmProfileId : null });
    if (kind === 'llm') form.value.hasApiKey = exists; else form.value.hasTtsApiKey = exists;
  } catch (e) { failure.value = String(e); } finally { working.value = false; }
}
const apiKey = ref('');
const removeKey = ref(false);
const working = ref(false);
const message = ref('');
const failure = ref('');
const saveState=ref('Alle Änderungen gespeichert');
let autoTimer:ReturnType<typeof setTimeout>|undefined;
let savedFingerprint='';
function fingerprint(){return JSON.stringify({form:form.value,apiKey:apiKey.value,removeKey:removeKey.value,ttsKey:ttsKey.value,removeTtsKey:removeTtsKey.value});}
savedFingerprint=fingerprint();
const models = ref<string[]>([]);
async function openExternal(url: string) { try { await openUrl(url); } catch (e) { failure.value = String(e); } }
async function persist(includeChildren=false) {
  if(colorError.value) throw 'Bitte gültige Hex-Farben eingeben, z. B. #375e4b';
  if(includeChildren){await profileEditor.value?.flush();await voiceEditor.value?.flush();}
  syncLlm();
  const { hasApiKey: _, hasTtsApiKey: __, ...settings } = form.value;
  const saved = await invoke<Settings>('save_settings', { settings, apiKey: apiKey.value || null, removeKey: removeKey.value, ttsApiKey: ttsKey.value || null, removeTtsKey: removeTtsKey.value });
  applySaved(saved); apiKey.value = ''; ttsKey.value = ''; removeKey.value = false; removeTtsKey.value = false; emit('saved', saved);
  savedFingerprint=fingerprint();
}
function applySaved(saved:Settings){form.value={...form.value,...saved,theme:saved.theme ?? 'paper',fontFamily:saved.fontFamily ?? 'serif',tts:saved.tts ?? form.value.tts,themeColors:copy(saved.themeColors ?? {}),themeVersions:copy(saved.themeVersions ?? []),llmProfiles:copy(saved.llmProfiles ?? []),activeLlmProfileId:saved.activeLlmProfileId ?? ''};providerId.value=presetFor(form.value.baseUrl).id;}
async function save(includeChildren=false) {
  working.value = true; failure.value = ''; message.value = '';
  try { await persist(includeChildren); saveState.value='Alle Änderungen gespeichert'; } catch (e) { failure.value = String(e);saveState.value='Speichern fehlgeschlagen'; }
  finally { working.value = false; }
}
function scheduleSave(){
  if(autoTimer)clearTimeout(autoTimer);
  if(fingerprint()===savedFingerprint || colorError.value)return;
  saveState.value='Speichert automatisch …';
  autoTimer=setTimeout(()=>{autoTimer=undefined;if(working.value){scheduleSave();return;}void save();},800);
}
watch([form,apiKey,removeKey,ttsKey,removeTtsKey],scheduleSave,{deep:true});
async function close(){if(autoTimer){clearTimeout(autoTimer);autoTimer=undefined;}if(fingerprint()!==savedFingerprint){await save(true);if(failure.value)return;}try{await profileEditor.value?.flush();await voiceEditor.value?.flush();emit('close');}catch(e){failure.value=String(e);}}
async function flush(){if(autoTimer){clearTimeout(autoTimer);autoTimer=undefined;}if(fingerprint()!==savedFingerprint)await persist();await profileEditor.value?.flush();await voiceEditor.value?.flush();}
onUnmounted(()=>{if(autoTimer)clearTimeout(autoTimer);});
async function test() {
  working.value = true; failure.value = ''; message.value = '';
  try { await persist(); message.value = await invoke<string>('test_provider'); } catch (e) { failure.value = String(e); }
  finally { working.value = false; }
}
async function reloadModels() {
  working.value = true; failure.value = ''; message.value = '';
  try { await persist(); models.value = await invoke<string[]>('list_models'); message.value = `${models.value.length} Modelle geladen. Die Modell-ID bleibt manuell editierbar.`; }
  catch (e) { failure.value = String(e); }
  finally { working.value = false; }
}
function guardClose() {if(working.value || profileDirty.value || voiceDirty.value || !!autoTimer) throw new Error('Konfiguration wird noch gespeichert. Bitte kurz warten.');}
defineExpose({guardClose,flush});
</script>
<template>
  <main class="settings-page" :style="themeVariables(form)" aria-label="Einstellungen">
    <section class="settings-dialog">
      <div class="dialog-heading"><span class="eyebrow">KONFIGURATION</span><button :disabled="working" aria-label="Zur Werkstatt zurück" @click="close">← Zur Werkstatt</button></div>
      <h2>Deine Werkstatt.</h2>
      <div class="settings-layout"><nav class="settings-tabs" role="tablist" aria-label="Einstellungsbereiche"><button v-for="(item, index) in tabs" :id="`tab-${item.id}`" :key="item.id" type="button" role="tab" :aria-selected="tab === item.id" :aria-controls="`panel-${item.id}`" :tabindex="tab === item.id ? 0 : -1" @click="tab = item.id" @keydown="tabKey($event, index)">{{ item.name }}</button></nav>
      <form @submit.prevent="save(true)">
        <section v-show="tab === 'overview'" id="panel-overview" role="tabpanel" aria-labelledby="tab-overview" class="settings-panel">
          <span class="eyebrow">ALLES AN EINEM ORT</span><h3>Mach die Werkstatt zu deiner.</h3><p class="settings-description">Wähle deinen KI-Anbieter, passe die Lesefläche an und hinterlege die Stimme für dein Hörbuch.</p>
          <div class="overview-grid"><button type="button" @click="tab = 'llm'"><span class="overview-icon">Aa</span><strong>LLM</strong><span>{{ form.baseUrl ? form.providerName : 'Noch kein Anbieter eingerichtet' }}</span><small>{{ form.model || 'Anbieter wählen → Key eingeben → Modelle laden' }}</small></button><button type="button" @click="tab = 'themes'"><span class="overview-icon">◐</span><strong>Themes</strong><span>{{ previewTheme.name }}</span><small>{{ form.fontSize }} px · Zeilenabstand {{ form.lineHeight }}</small></button><button type="button" @click="tab = 'tts'"><span class="overview-icon">♫</span><strong>TTS</strong><span>{{ form.tts.providerName || 'Stimme vorbereiten' }}</span><small>{{ form.ttsProfiles?.length ?? 0 }} eigene Anbieterprofile</small></button></div>
          <div class="setup-guide"><strong>So startest du mit KI</strong><ol><li>Unter LLM einen Anbieter auswählen.</li><li>Eigenen API-Key eintragen und „Modelle laden“ klicken.</li><li>Ein Textmodell wählen und die Verbindung testen.</li><li>Nach der automatischen Speicherung die Rechtschreibung prüfen.</li></ol></div>
        </section>
        <section v-show="tab === 'themes'" id="panel-themes" role="tabpanel" aria-labelledby="tab-themes" class="settings-panel">
          <div class="theme-layout"><div class="theme-options"><button v-for="theme in allThemes" :key="theme.id" type="button" :disabled="working" :aria-pressed="form.theme === theme.id" :class="{ selected: form.theme === theme.id }" @click="form.theme = theme.id"><span class="theme-tile-preview" :style="{background:themePreviewColors(theme.id).background,color:themePreviewColors(theme.id).ink}"><span class="tile-sidebar" :style="{background:themePreviewColors(theme.id).sidebar}"></span><span class="tile-paper" :style="{background:themePreviewColors(theme.id).paper}"><b>Aa</b><i :style="{background:themePreviewColors(theme.id).accent,color:themePreviewColors(theme.id).accentText}">Ab</i><i :style="{background:themePreviewColors(theme.id).button,color:themePreviewColors(theme.id).buttonText}">Ab</i><em :style="{textDecorationColor:themePreviewColors(theme.id).error}">Fehler</em></span></span><strong>{{ theme.name }}</strong><small>{{ theme.description }}</small></button><button type="button" class="add-theme" :disabled="working" @click="addTheme">＋ Theme-Version anlegen</button></div><div class="theme-editor">
          <div v-if="activeVersion" class="theme-version-heading"><label for="theme-version-name">Name der Version</label><input id="theme-version-name" v-model="activeVersion.name" maxlength="100"><button type="button" :disabled="working" @click="deleteTheme">Version löschen</button></div>
          <p class="settings-description">Alle Varianten stehen links mit ihren aktuellen Farben. Die große Vorschau zeigt die ausgewählte Version.</p>
          <div class="theme-preview" :style="{ background: colors.paper, color: colors.ink, fontSize: `${form.fontSize}px`, lineHeight: form.lineHeight, fontFamily: form.fontFamily === 'sans' ? 'Avenir Next, sans-serif' : 'Georgia, serif' }"><small>VORSCHAU DER LESEFASSUNG</small><p>Jede Geschichte beginnt mit Worten.<br>Und findet irgendwann ihre eigene Stimme.</p><div class="theme-preview-buttons"><button type="button" class="primary">Hauptbutton</button><button type="button">Standardbutton</button><button type="button" disabled>Deaktiviert</button><button type="button" class="preview-selected">Aktive Auswahl</button></div><div class="theme-preview-marks"><span class="mark-red">Fehler</span><span class="mark-green">Neueste Version</span><span class="mark-orange">Mehrere Versionen</span></div></div>
          <div class="theme-color-heading"><strong>Eigene Farben für {{ previewTheme.name }}</strong><button class="reset-theme-colors" type="button" :disabled="working" @click="resetColors">Farben zurücksetzen</button></div><p class="theme-color-note">Jedes Theme behält seine eigenen Farben. Änderungen werden automatisch gespeichert. Hover ist die Farbe beim Darüberfahren mit der Maus.</p>
          <fieldset v-for="group in colorGroups" :key="group.name" :disabled="working" class="theme-color-group"><legend>{{ group.name }}</legend><div class="theme-color-grid"><div v-for="[key,label] in group.fields" :key="key" class="theme-color-field"><label :for="`color-${key}`">{{ label }}</label><div><input :id="`color-${key}`" type="color" :value="colors[key]" @input="setColor(key,($event.target as HTMLInputElement).value)"><input :aria-label="`${label} · Hex-Farbe`" type="text" maxlength="7" spellcheck="false" :value="form.themeColors[form.theme]?.[key] ?? colors[key]" :aria-invalid="Boolean(form.themeColors[form.theme]?.[key] && !validColor(form.themeColors[form.theme]![key]!))" @input="setColor(key,($event.target as HTMLInputElement).value)"></div></div></div></fieldset><p v-if="colorError" role="alert">Bitte gültige Hex-Farben eingeben, z. B. #375e4b.</p>
          <label for="font-family">Schrift</label><select id="font-family" v-model="form.fontFamily" :disabled="working"><option value="serif">Buchschrift · Serif</option><option value="sans">Klare Schrift · Sans Serif</option></select>
        <fieldset :disabled="working"><legend>Lesefassung</legend>
          <div class="settings-columns"><div><label for="font-size">Schriftgröße · {{ form.fontSize }} px</label><input id="font-size" v-model.number="form.fontSize" type="range" min="14" max="30" step="1"></div><div><label for="line-height">Zeilenabstand · {{ form.lineHeight }}</label><input id="line-height" v-model.number="form.lineHeight" type="range" min="1.3" max="2.6" step="0.1"></div></div>
        </fieldset>
        </div></div>
        </section>
        <section v-show="tab === 'llm'" id="panel-llm" role="tabpanel" aria-labelledby="tab-llm" class="settings-panel">
        <div class="provider-layout"><div class="llm-profile-list"><button v-for="p in form.llmProfiles" :key="p.id" type="button" :class="{selected:form.activeLlmProfileId===p.id}" :disabled="working || !!apiKey" @click="chooseLlm(p)"><strong>{{ p.name }}</strong><small>{{ p.model || 'Modell offen' }}</small></button><button type="button" :disabled="working || !!apiKey" @click="addLlm">＋ LLM-Provider</button></div><div class="llm-profile-editor">
        <fieldset :disabled="working"><legend>KI-Anbieter für die Rechtschreibprüfung</legend>
          <label for="llm-provider">Anbieter auswählen</label><select id="llm-provider" :value="providerId" :disabled="working || !!apiKey" @change="selectProvider('llm', ($event.target as HTMLSelectElement).value)"><option v-for="preset in llmPresets" :key="preset.id" :value="preset.id">{{ preset.name }}</option></select>
          <small v-if="apiKey">API-Key erst speichern oder die Eingabe leeren, bevor du den Anbieter wechselst.</small>
          <div class="preset-help"><p>{{ provider.hint }}</p><a v-if="provider.keyUrl" :href="provider.keyUrl" @click.prevent="openExternal(provider.keyUrl)" target="_blank" rel="noopener noreferrer">API-Key beim Anbieter erstellen ↗</a><a v-if="provider.docsUrl" :href="provider.docsUrl" @click.prevent="openExternal(provider.docsUrl)" target="_blank" rel="noopener noreferrer">Anbieter-Dokumentation ↗</a></div>
          <p class="settings-description">OpenAI-kompatible Chat-Completions-API, z. B. ein lokaler Server. Ohne Konfiguration bleibt die Textbearbeitung vollständig lokal.</p>
          <label for="provider-name">Anbietername</label><input id="provider-name" v-model="form.providerName" maxlength="100" placeholder="Mein lokaler Anbieter">
          <details class="advanced-provider" :open="providerId === 'custom'"><summary>Erweitert · Name und API-Adresse</summary><label for="base-url">API-Basis-URL</label><input id="base-url" v-model="form.baseUrl" type="url" placeholder="http://localhost:1234/v1" autocomplete="off"></details>
          <label for="api-key">API-Key <span class="field-hint">{{ form.hasApiKey ? '· in lokaler Datei vorhanden' : '· optional bei lokalen Servern' }}</span></label>
          <input id="api-key" v-model="apiKey" type="password" autocomplete="new-password" :placeholder="form.hasApiKey ? 'Leer lassen, um vorhandenen Key zu behalten' : 'Key eingeben, falls Anbieter ihn benötigt'" :disabled="removeKey">
          <label v-if="form.hasApiKey" class="checkbox-field"><input v-model="removeKey" type="checkbox"> Gespeicherten Key für diese URL entfernen</label>
          <small>Schlüssel werden in der lokalen App-Datei gespeichert und nie als Klartext in Projektdateien abgelegt. Eine andere URL verwendet einen eigenen Key.</small>
          <label for="model-id">Modell-ID</label><input id="model-id" v-model="form.model" list="available-models" maxlength="200" placeholder="Exakte Modell-ID des Anbieters"><select v-if="models.length" id="loaded-models" v-model="form.model" aria-label="Geladenes Modell auswählen"><option value="">Modell auswählen …</option><option v-for="model in models" :key="model" :value="model">{{ model }}</option></select><datalist id="available-models"><option v-for="model in models" :key="model" :value="model" /></datalist>
          <div class="provider-tools"><button type="button" :disabled="working || !form.baseUrl" @click="reloadModels">Modelle laden</button><button type="button" :disabled="working || !form.baseUrl || !form.model" @click="test">Verbindung testen</button></div>
          <button v-if="activeLlm" class="delete-provider" type="button" :disabled="working || !!apiKey" @click="deleteLlm">Diesen LLM-Provider löschen</button>
          <p class="settings-description">Ein Verbindungstest sendet nur einen Testsatz. Dein Dokument wird erst beim Klick auf „Rechtschreibung prüfen“ an den eingestellten Anbieter übertragen.</p>
        </fieldset>
        </div></div>
        </section>
        <section v-show="tab === 'tts'" id="panel-tts" role="tabpanel" aria-labelledby="tab-tts" class="settings-panel">
          <TtsProfiles ref="profileEditor" :settings="form" @updated="profileUpdated" @dirty="profileDirty=$event" />
        </section>
        <section v-show="tab === 'voice'" id="panel-voice" role="tabpanel" aria-labelledby="tab-voice" class="settings-panel">
          <VoiceProfiles ref="voiceEditor" :settings="form" @dirty="voiceDirty=$event" />
        </section>
        <p v-if="working" role="status">Bitte warten …</p><p v-if="message" role="status" class="success-message">{{ message }}</p><p v-if="failure" role="alert" class="failure-message">{{ failure }}</p>
        <div class="settings-footer" role="status"><span>{{ saveState }}</span></div>
      </form>
      </div>
    </section>
  </main>
</template>
