<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, nextTick, watch } from 'vue';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { Document, Project, Settings, Suggestion, DecisionResult, SourceStructure, FigureScriptState } from './types';
import SettingsDialog from './SettingsDialog.vue';
import { themeVariables } from './themeColors';
import AnnotatedEditor from './AnnotatedEditor.vue';
import BlockWorkspace from './BlockWorkspace.vue';
import TimelineWorkspace from './TimelineWorkspace.vue';
import CharacterWorkspace from './CharacterWorkspace.vue';
import FigureScriptWorkspace from './FigureScriptWorkspace.vue';
import ResizeHandle from './ResizeHandle.vue';
import {usePanelWidth} from './panelWidth';
import type { TextChange, EditorMark, HistoryStatus, ProjectSummary } from './types';
import { paragraphRanges, chapterRanges, byteOffset, characterOffset as utf16Offset } from './textNavigation';
import type { CursorPosition, SearchHit, SearchResults } from './types';
import { errorRange } from './textMarks';

const project = ref<Project | null>(null);
const selectedId = ref('');
const draft = ref('');
const sourceDraft=ref<string|null>(null);
const sourceStructure=ref<SourceStructure|null>(null);
const structureError=ref('');
const translationMessage=ref('');
const savedText = ref('');
const busy = ref(false);
const saving = ref(false);
const error = ref('');
const saveConfirmation = ref('');
const historyStatus = ref<HistoryStatus>({canUndo:false,canRedo:false,undoCount:0,redoCount:0});
const originalVisible = ref(false);
const modal = ref<'paste' | 'project' | null>(null);
const title = ref('');
const paste = ref('');
const importAuthor=ref(''),importSourceCitation=ref(''),importPublicationYear=ref('');
const metadataAuthor=ref(''),metadataSourceCitation=ref(''),metadataPublicationYear=ref('');
const settingsVisible = ref(false);
const settingsEditor=ref<InstanceType<typeof SettingsDialog>>();
const themePreview=ref<Settings|null>(null);
const settingsTab=ref('overview');
const projectsVisible = ref(false);
const libraryCollapsed=ref(false);
const scriptFigureList=ref<{name:string;count:number}[]>([]),scriptFigureFilter=ref('');
const workspaceHost=ref<HTMLElement>();
const {width:libraryWidth,maximum:libraryMax}=usePanelWidth('audiobook-studio.library-width',240,160,480,workspaceHost,540);
try { libraryCollapsed.value=localStorage.getItem('audiobook-studio.library-collapsed')==='true'; } catch { /* Storage can be unavailable in embedded previews. */ }
function toggleLibrary() {libraryCollapsed.value=!libraryCollapsed.value;try {localStorage.setItem('audiobook-studio.library-collapsed',String(libraryCollapsed.value));} catch { /* The current layout still works without storage. */ }}
const exportVisible = ref(false);
const exportMessage = ref('');
const projectList = ref<ProjectSummary[]>([]);
const projectSearch = ref('');
const projectCreatedFilter=ref(''),projectUpdatedFilter=ref('');
const projectProgressFilter=ref('all');
type ProjectSort='name'|'createdAt'|'updatedAt'|'voicedPercent';
const projectSort=ref<ProjectSort>('updatedAt'),projectSortAscending=ref(false);
const recentProjects=computed(()=>[...projectList.value].sort((a,b)=>b.updatedAt.localeCompare(a.updatedAt)).slice(0,9));
const filteredProjects=computed(()=>projectList.value.filter((p)=>{
  const progress=p.voicedPercent;
  return p.name.toLocaleLowerCase('de-DE').includes(projectSearch.value.trim().toLocaleLowerCase('de-DE'))
    && (!projectCreatedFilter.value || p.createdAt.startsWith(projectCreatedFilter.value))
    && (!projectUpdatedFilter.value || p.updatedAt.startsWith(projectUpdatedFilter.value))
    && (projectProgressFilter.value==='all' || (projectProgressFilter.value==='unknown' ? progress==null : progress!=null && (projectProgressFilter.value==='complete' ? progress>=100 : progress<100)));
}).sort((a,b)=>{
  const key=projectSort.value;
  if(key==='voicedPercent') {
    if(a.voicedPercent==null) return b.voicedPercent==null ? a.name.localeCompare(b.name,'de') : 1;
    if(b.voicedPercent==null) return -1;
    return (a.voicedPercent-b.voicedPercent)*(projectSortAscending.value?1:-1) || a.name.localeCompare(b.name,'de');
  }
  return a[key].localeCompare(b[key],'de')*(projectSortAscending.value?1:-1) || a.name.localeCompare(b.name,'de');
}));
const pageSizes=[10,25,50];
function storedSize(){try{const size=Number(localStorage.getItem('page-reader-project-page-size'));return pageSizes.includes(size)?size:10;}catch{return 10;}}
const projectPageSize=ref(storedSize()),projectPage=ref(1);
const projectPageCount=computed(()=>Math.max(1,Math.ceil(filteredProjects.value.length/projectPageSize.value)));
const shownProjects=computed(()=>filteredProjects.value.slice((projectPage.value-1)*projectPageSize.value,projectPage.value*projectPageSize.value));
watch([projectSearch,projectCreatedFilter,projectUpdatedFilter,projectProgressFilter,projectSort,projectSortAscending,projectPageSize],()=>{projectPage.value=1;});
watch(projectPageSize,size=>{try{localStorage.setItem('page-reader-project-page-size',String(size));}catch{/* nur Komfort */}});
watch(projectPageCount,count=>{if(projectPage.value>count)projectPage.value=count;});
async function deleteEntry(entry:ProjectSummary) {
 if(!window.confirm(`Projekt „${entry.name}“ löschen?\n\nDer Ordner wird in den Unterordner „_old“ daneben verschoben:\n${entry.path}`))return;
 await action(async()=>{const open=entry.path===project.value?.path;if(open)await flush();await invoke('delete_project',{path:entry.path});if(open){window.location.reload();return;}await loadProjects();});
}
function sortProjects(key:ProjectSort):void {if(projectSort.value===key) projectSortAscending.value=!projectSortAscending.value;else {projectSort.value=key;projectSortAscending.value=key==='name';}}
function projectProgress(entry:ProjectSummary):string {return entry.voicedPercent==null?'–':`ca. ${entry.voicedPercent} %`;}
const projectLabel = computed(()=>project.value?.name === 'Unbenanntes Projekt' ? project.value.documents[0]?.title ?? project.value.name : project.value?.name);
const automaticProjectName = computed(()=>Array.from(paste.value.split(/\r?\n/u).find(line=>line.trim())?.trim() ?? 'Neue Geschichte').slice(0,40).join(''));
const newProjectName=ref('');
const newProjectParent=ref('');
const renamePath=ref('');
const renameName=ref('');
async function chooseNewParent() { const path=await open({directory:true,multiple:false,title:'Übergeordneten Ordner für neues Projekt wählen'}); if(typeof path==='string') newProjectParent.value=path; }
async function createEmptyProject() { await action(async()=>{loadProject(await invoke<Project>('create_empty_project',{name:newProjectName.value.trim(),parent:newProjectParent.value || null}));newProjectName.value='';await loadProjects();}); }
async function renameEntry() { await action(async()=>{const updated=await invoke<Project>('rename_project',{path:renamePath.value,name:renameName.value.trim()});if(updated.path===project.value?.path) project.value=updated;renamePath.value='';await loadProjects();}); }
async function showFolder(path:string) { await action(async()=>{await invoke('show_project_folder',{path});}); }
async function loadProjects() { projectList.value=(await invoke<ProjectSummary[]>('list_projects')).map((entry)=>({...entry,createdAt:entry.createdAt ?? '',updatedAt:entry.updatedAt ?? '',voicedPercent:entry.voicedPercent ?? null})); }
async function showProjects() { projectsVisible.value=true;projectSearch.value='';await action(loadProjects); }
async function chooseProject(path:string) {
  await action(async()=>{
    if(path!==project.value?.path) loadProject(await invoke<Project>('open_project',{path}));
    projectsVisible.value=false;
  });
}
async function importProjectArchive() {
  await action(async()=>{
    const path=await open({multiple:false,title:'Projekt-ZIP importieren',filters:[{name:'Page-Reader-Projekt',extensions:['zip']}]});
    if(typeof path==='string') {loadProject(await invoke<Project>('import_project_archive',{path}));projectsVisible.value=false;}
  });
}
function exportName(name:string) { return Array.from(name.replace(/[<>:"/\\|?*\u0000-\u001f]/gu,'-').replace(/[. ]+$/u,'')).slice(0,64).join('') || 'Geschichte'; }
async function exportCurrent(fullProject:boolean) {
  await action(async()=>{
    exportMessage.value='';
    const extension=fullProject?'zip':'txt';
    const name=fullProject ? projectLabel.value ?? 'Geschichte' : document.value?.title ?? 'Text';
    const selected=await save({title:fullProject?'Projekt mit allen Änderungen exportieren':'Aktuelle Lesefassung exportieren',defaultPath:`${exportName(name)}.${extension}`,filters:[{name:fullProject?'Projekt mit Historie':'UTF-8-Text',extensions:[extension]}]});
    if(!selected) return;
    const path=selected.toLowerCase().endsWith(`.${extension}`)?selected:`${selected}.${extension}`;
    const result=fullProject ? await invoke<string>('export_project',{path}) : await invoke<string>('export_text',{documentId:selectedId.value,expectedRevision:document.value!.revision,path});
    exportMessage.value=`${fullProject?'Projekt mit Historie':'Aktueller Text'} exportiert: ${result}`;
    exportVisible.value=false;
  });
}
function projectDate(value:string) { if(!value)return '–';const iso=value.replace(' ','T');const date=new Date(/[zZ]$|[+-]\d\d:\d\d$/u.test(iso)?iso:`${iso}Z`);return Number.isNaN(date.getTime())?'–':date.toLocaleDateString('de-DE'); }

type PdfRepeat={id:string;label:string;count:number;examples:string[];origin:string};
const pdfRepeats=ref<PdfRepeat[]>([]);
const pdfRepeatIds=ref<string[]>([]);
const pdfCleanupVisible=ref(false);
const pdfCleanupRevision=ref(0);
const pdfCleanupDoc=ref('');
const pdfSelectedLine=ref<string|null>(null);
async function showPdfCleanup() {
  const selected=draft.value.slice(selection.value.from,selection.value.to).trim();
  await action(async()=>{
    pdfSelectedLine.value=selected && !selected.includes('\n') && !selected.includes('\r') && Array.from(selected).length<=160 ? selected : null;
    pdfCleanupDoc.value=selectedId.value;pdfCleanupRevision.value=document.value!.revision;
    pdfRepeats.value=await invoke<PdfRepeat[]>('inspect_pdf_repeats',{documentId:pdfCleanupDoc.value,expectedRevision:pdfCleanupRevision.value,selectedLine:pdfSelectedLine.value});
    pdfRepeatIds.value=[];pdfCleanupVisible.value=true;
  });
}
async function applyPdfCleanup() { await action(async()=>{
  const updated=await invoke<Project>('exclude_pdf_repeats',{documentId:pdfCleanupDoc.value,expectedRevision:pdfCleanupRevision.value,candidateIds:pdfRepeatIds.value,selectedLine:pdfSelectedLine.value});
  project.value=updated;selectDocument(updated.documents.find(d=>d.id===pdfCleanupDoc.value));pdfCleanupVisible.value=false;
  await loadSuggestions();await loadChanges();await restoreCursor();
}); }
const settings = ref<Settings>({ providerName: 'Eigener Anbieter', baseUrl: '', model: '', fontSize: 19, lineHeight: 1.9, hasApiKey: false });
const workspaceMode = ref<'edit' | 'spelling' | 'characters' | 'blocks' | 'timeline'>('edit');
const blocksWorking=ref(false);
const timelineWorking=ref(false);
const charactersWorking=ref(false);
const scriptWorking=ref(false);
const spellingView=ref<'text'|'script'>('text');
const blockEditor=ref<InstanceType<typeof BlockWorkspace>>();
const characterEditor=ref<InstanceType<typeof CharacterWorkspace>>();
const figureScriptEditor=ref<InstanceType<typeof FigureScriptWorkspace>>();
const focusedTextRange=ref<{startByte:number;endByte:number}|null>(null);
const locked=computed(()=>busy.value || blocksWorking.value || timelineWorking.value || charactersWorking.value || scriptWorking.value);
async function goToBlocks() {await action(async()=>{workspaceMode.value='blocks';searchVisible.value=false;});}
async function goToTimeline() {await action(async()=>{workspaceMode.value='timeline';searchVisible.value=false;});}
async function goToCharacters() {await action(async()=>{workspaceMode.value='characters';searchVisible.value=false;});}
async function leaveBlocks(mode:'edit'|'spelling') {await action(async()=>{workspaceMode.value=mode;await nextTick();await restoreCursor();});}
const suggestions = ref<Suggestion[]>([]);
const analysisMessage = ref('');
const editor = ref<InstanceType<typeof AnnotatedEditor>>();
const selection = ref({from:0,to:0});
const paragraphList = computed(()=>paragraphRanges(displayText.value));
const currentParagraph = computed(()=>Math.max(0,paragraphList.value.findIndex((_,i)=>selection.value.from < (paragraphList.value[i+1]?.from ?? displayText.value.length+1))));
function goToParagraph(index:number) { const p=paragraphList.value[index]; if(p && !busy.value) editor.value?.select(p.from,p.from); }
const chapterList=computed(()=>{
 const detected=chapterRanges(displayText.value);
 if(sourceDraft.value!==null || dirty.value || sourceStructure.value?.kind!=='chapters' || !sourceStructure.value.entries.length)return detected;
 return sourceStructure.value.entries.map(entry=>({label:entry.label,from:utf16Offset(displayText.value,entry.startByte),to:utf16Offset(displayText.value,entry.endByte)}));
});
const currentChapter=computed(()=>Math.max(0,chapterList.value.findIndex((_,index)=>selection.value.from<(chapterList.value[index+1]?.from ?? displayText.value.length+1))));
function goToChapter(index:number){const chapter=chapterList.value[index];if(chapter && !busy.value)editor.value?.select(chapter.from,chapter.from);}
const searchVisible=ref(false);
const searchQuery=ref('');
const changesOnly=ref(false);
const caseSensitive=ref(false);
const searchResults=ref<SearchResults|null>(null);
const searchMessage=ref('');
const searchSignature=ref('');
const currentSearchSignature=computed(()=>JSON.stringify([project.value?.path,project.value?.documents.map(d=>[d.id,d.revision]),searchQuery.value.trim(),changesOnly.value,caseSensitive.value]));
const searchStale=computed(()=>Boolean(searchResults.value && (dirty.value || searchSignature.value!==currentSearchSignature.value)));
async function showSearch() {
  if(sourceMode.value) return;
  searchVisible.value=true;
  await nextTick();
  window.document.getElementById('text-search')?.focus();
}
async function runSearch() {
  await action(async()=>{
    const result=await invoke<SearchResults>('search_project',{query:searchQuery.value.trim(),changesOnly:changesOnly.value,caseSensitive:caseSensitive.value});
    searchResults.value=result;searchSignature.value=currentSearchSignature.value;
    searchMessage.value=result.truncated ? 'Mehr als 200 Treffer. Bitte den Suchbegriff eingrenzen.' : `${result.hits.length} Treffer im Projekt`;
  });
}
async function jumpToHit(hit:SearchHit) {
  if(searchStale.value) return;
  let located=false;
  await action(async()=>{
    const target=project.value?.documents.find(d=>d.id===hit.documentId);
    if(!target || target.revision!==hit.revision) throw new Error('Text geändert. Bitte erneut suchen.');
    await invoke('validate_search_hit',{documentId:hit.documentId,expectedRevision:hit.revision,startByte:hit.startByte,endByte:hit.endByte,changeId:hit.changeId});
    if(selectedId.value!==target.id) selectDocument(target);
    if(hit.changeId) {await loadSuggestions();chooseMarks([`c:${hit.changeId}`]);}
    located=true;
  });
  if(located) { await nextTick(); editor.value?.select(characterOffset(hit.startByte),characterOffset(hit.endByte)); }
}
let cursorTimer:ReturnType<typeof setTimeout>|undefined;
let cursorPending:Promise<void>|null=null;
let cursorChanged=false;
function updateSelection(range:{from:number;to:number}) {
  selection.value=range;
  if(busy.value || sourceMode.value) return;
  cursorChanged=true;
  if(cursorTimer) clearTimeout(cursorTimer);
  cursorTimer=setTimeout(()=>{void saveCursor().catch(showError);},500);
}
async function saveCursor() {
  if(cursorTimer) clearTimeout(cursorTimer);
  if(cursorPending) await cursorPending;
  if(sourceMode.value || !cursorChanged || !document.value || dirty.value) return;
  cursorChanged=false;
  const text=draft.value;
  const args={documentId:selectedId.value,expectedRevision:document.value.revision,startByte:byteOffset(text,selection.value.from),endByte:byteOffset(text,selection.value.to)};
  const job=invoke<void>('save_cursor',args);
  cursorPending=job;
  try {await job;} catch(e) {cursorChanged=true;throw e;} finally {if(cursorPending===job) cursorPending=null;}
}
async function restoreCursor() {
  if(!document.value || sourceMode.value) return;
  const identity=`${project.value?.path}/${selectedId.value}`;
  const position=await invoke<CursorPosition|null>('get_cursor',{documentId:selectedId.value});
  if(position && typeof position.startByte==='number' && identity===`${project.value?.path}/${selectedId.value}`) {
    await nextTick();
    const from=characterOffset(position.startByte),to=characterOffset(position.endByte);
    selection.value={from,to};editor.value?.select?.(from,to,false);
  }
  cursorChanged=false;
}
const changes = ref<TextChange[]>([]);
const selectedMarks = ref<string[]>([]);
const focusedChanges = computed(()=>changes.value.filter(c=>selectedMarks.value.includes(`c:${c.id}`)));
const shownSuggestions = computed(()=>selectedMarks.value.length ? suggestions.value.filter(s=>selectedMarks.value.includes(`s:${s.id}`)) : suggestions.value);
function characterOffset(byte:number) { return utf16Offset(draft.value,byte); }
const marks = computed<EditorMark[]>(()=>sourceMode.value || dirty.value ? [] : [
  ...changes.value.map(c=>({id:`c:${c.id}`,from:characterOffset(c.startByte),to:characterOffset(c.endByte),color:c.versions.length>2 ? 'orange' as const : 'green' as const})),
  ...suggestions.value.filter(s=>s.status==='pending').map(s=>{const range=errorRange(s.oldText,s.proposedText);const start=characterOffset(s.startByte);return {id:`s:${s.id}`,from:start+range.from,to:start+range.to,color:'red' as const};}),
]);
const scopeLabel = computed(()=>selection.value.from===selection.value.to ? 'Gesamtes Dokument' : 'Markierte Passage');
const checkScope=computed(()=>selection.value.from===selection.value.to ? 'gesamten Text' : 'Auswahl');
function chooseMarks(ids: string[]) { selectedMarks.value=ids; workspaceMode.value='spelling'; }
async function loadChanges() {
  const docId=selectedId.value;
  if(!docId) return;
  const [result,status]=await Promise.all([
    invoke<TextChange[]>('list_changes',{documentId:docId}),
    invoke<HistoryStatus>('get_history_status',{documentId:docId}),
  ]);
  if(selectedId.value===docId) {changes.value=result;historyStatus.value=status;}
}
async function moveHistory(redo: boolean) {
  await action(async()=>{
    const result=await invoke<DecisionResult>('history_step',{documentId:selectedId.value,expectedRevision:document.value!.revision,redo});
    project.value=result.project;
    selectDocument(result.project.documents.find(d=>d.id===result.documentId));
    suggestions.value=result.suggestions;
    await loadChanges(); await restoreCursor();
  });
}
async function manualSave() {
  if(locked.value || saving.value || !document.value) return;
  if(sourceMode.value) {await saveOriginal();return;}
  busy.value=true; saveConfirmation.value='';
  try {
    await flush(true); await saveCursor();
    saveConfirmation.value=`Gespeichert um ${new Date().toLocaleTimeString('de-DE',{hour:'2-digit',minute:'2-digit',second:'2-digit'})}`;
  } catch(e) {showError(e);} finally {busy.value=false;}
}
async function restoreVersion(change:TextChange,index:number) {
  await action(async()=>{
    const result=await invoke<DecisionResult>('restore_version',{documentId:selectedId.value,expectedRevision:document.value!.revision,changeId:change.id,versionIndex:index});
    project.value=result.project; selectDocument(result.project.documents.find(d=>d.id===result.documentId)); suggestions.value=result.suggestions; await loadChanges(); await restoreCursor();
  });
}
const providerConfigured = computed(() => Boolean(settings.value.baseUrl && settings.value.model));
const pendingCount = computed(() => suggestions.value.filter(s => s.status === 'pending').length);
const displaySettings=computed(()=>themePreview.value ?? settings.value);
const editorStyle = computed(() => ({ fontSize: `${displaySettings.value.fontSize}px`, lineHeight: displaySettings.value.lineHeight, fontFamily: displaySettings.value.fontFamily === 'sans' ? 'Avenir Next, Avenir, sans-serif' : undefined }));
const statusLabels = { pending: 'Offen', accepted: 'Angenommen', rejected: 'Abgelehnt', review_required: 'Zuordnung prüfen' };
let timer: ReturnType<typeof setTimeout> | undefined;
let pending: Promise<void> | null = null;
let unlisten: (() => void) | undefined;
const document = computed(() => project.value?.documents.find(d => d.id === selectedId.value));
// Current projects use the explicit original workflow. `paste` remains here only
// for compatibility with older serialized/test views; the backend now exposes
// pasted source bytes as the same editable-original mode as TXT imports.
const sourceMode=computed(()=>workspaceMode.value==='edit' && Boolean(document.value) && document.value?.sourceKind!=='paste');
const displayText=computed(()=>sourceMode.value ? sourceDraft.value ?? document.value?.originalText ?? '' : draft.value);
watch(()=>[workspaceMode.value,project.value?.path,selectedId.value],async(next,previous)=>{
  sourceDraft.value=null; sourceStructure.value=null; structureError.value='';originalVisible.value=false;
  if(sourceMode.value || (previous?.[0]==='edit' && document.value?.sourceKind!=='paste') || next[1]!==previous?.[1] || next[2]!==previous?.[2]) {searchVisible.value=false;selection.value={from:0,to:0};cursorChanged=false;}
  if(!sourceMode.value && workspaceMode.value!=='spelling') return;
  const identity=`${project.value?.path}/${selectedId.value}`;
  try { const result=sourceMode.value ? await invoke<SourceStructure>('get_source_structure',{documentId:selectedId.value}) : await invoke<SourceStructure>('get_block_structure',{documentId:selectedId.value,revision:document.value?.revision});
    if(identity===`${project.value?.path}/${selectedId.value}` && (sourceMode.value || workspaceMode.value==='spelling') && result && Array.isArray(result.entries) && Array.isArray(result.warnings)) sourceStructure.value=result;
  } catch(e) {if(identity===`${project.value?.path}/${selectedId.value}` && (sourceMode.value || workspaceMode.value==='spelling')) structureError.value=String(e);}
},{flush:'sync'});
function goToSection(index:number) {const section=sourceStructure.value?.entries[index];if(section && sourceDraft.value===null) editor.value?.select(utf16Offset(displayText.value,section.startByte),utf16Offset(displayText.value,section.startByte));}
const dirty = computed(() => draft.value !== savedText.value);
const originalDirty=computed(()=>sourceMode.value && sourceDraft.value!==null && sourceDraft.value!==document.value?.originalText);
const words = computed(() => displayText.value.trim().split(/\s+/u).filter(Boolean).length);
const paragraphs = computed(() => paragraphList.value.length);
const saveLabel = computed(() => sourceMode.value ? (saving.value ? 'Speichert neues Original …' : originalDirty.value ? 'Neues Original noch nicht gespeichert' : saveConfirmation.value || 'Original lokal gespeichert') : saving.value ? 'Speichert …' : dirty.value ? 'Ungespeicherte Änderungen' : saveConfirmation.value || 'Lokal gespeichert');

function selectDocument(d?: Document) {
  sourceDraft.value=null;
  cursorChanged=false;
  saveConfirmation.value=''; historyStatus.value={canUndo:false,canRedo:false,undoCount:0,redoCount:0};
  selectedId.value = d?.id ?? '';
  draft.value = d?.workingText ?? '';
  savedText.value = draft.value;
  suggestions.value = []; changes.value = []; selectedMarks.value = []; selection.value={from:0,to:0}; analysisMessage.value = '';
  spellingView.value='text';
  metadataAuthor.value=d?.author ?? '';metadataSourceCitation.value=d?.sourceCitation ?? '';metadataPublicationYear.value=d?.publicationYear==null?'':String(d.publicationYear);
}
function loadProject(next: Project, last = false) {
  exportMessage.value='';searchResults.value=null;searchMessage.value='';
  project.value = next;
  selectDocument(last ? next.documents[next.documents.length - 1] : next.documents[0]);
}
async function flush(force = false): Promise<void> {
  if (timer) clearTimeout(timer);
  if (pending) { await pending; if(!force) return; }
  const job = (async () => {
    saving.value = true;
    try {
      let forceSave=force;
      do {
      let wrote=false;
      while ((dirty.value || forceSave) && document.value) {
        forceSave=false;
        const wasDirty=dirty.value;
        const d = document.value;
        const text = draft.value;
        const revision = await invoke<number>('save_document', { documentId: d.id, expectedRevision: d.revision, text });
        d.workingText = text;
        d.revision = revision;
        savedText.value = text;
        wrote=true;
        if(wasDirty) suggestions.value.forEach(s => { if (s.status === 'pending') s.status = 'review_required'; });
        if(wasDirty) selectedMarks.value=[];
      }
      if (wrote && document.value) await loadChanges();
      } while (dirty.value && document.value);
      await saveCursor();
    } finally { saving.value = false; }
  })();
  pending=job;
  try { await job; } finally { if(pending===job) pending = null; }
}
async function saveFigureScriptText(text:string) {
 if(!document.value)throw new Error('Dokument fehlt.');
 if(dirty.value)await flush();
 const d=document.value,revision=await invoke<number>('save_document',{documentId:d.id,expectedRevision:d.revision,text});
 d.workingText=text;d.revision=revision;draft.value=text;savedText.value=text;suggestions.value.forEach(s=>{if(s.status==='pending')s.status='review_required';});selectedMarks.value=[];await loadChanges();
 try{sourceStructure.value=await invoke<SourceStructure>('get_block_structure',{documentId:d.id,revision});}catch(e){structureError.value=String(e);}
 return revision;
}
function edit(text: string) {
  if(sourceMode.value) {sourceDraft.value=text;return;}
  saveConfirmation.value='';
  draft.value = text;
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => { void flush().catch(showError); }, 650);
}
async function translateOriginal(sourceLanguage:'Englisch'|'Französisch') {
  if(!document.value || !sourceMode.value)return;
  if(originalDirty.value && !window.confirm('Die noch nicht gespeicherte Originalbearbeitung durch die Übersetzung ersetzen?'))return;
  translationMessage.value=`${sourceLanguage} wird vollständig ins Deutsche übersetzt …`;
  await action(async()=>{
    const translated=await invoke<string>('translate_original',{documentId:selectedId.value,expectedRevision:document.value!.revision,sourceLanguage});
    sourceDraft.value=translated;selection.value={from:0,to:0};
    translationMessage.value='Übersetzung ist als Entwurf eingesetzt. Prüfe sie und speichere sie anschließend ausdrücklich als neues Original.';
  });
}
async function saveOriginal() {
  if(!document.value || !originalDirty.value || saving.value)return;
  if(document.value.workingText!==document.value.originalText && !window.confirm('In „02 Textprüfung“ gibt es bereits Änderungen. Das neue Original ersetzt diese Lesefassung. Fortfahren?'))return;
  saving.value=true;saveConfirmation.value='';
  try {
    const id=document.value.id;
    const updated=await invoke<Project>('save_original_document',{documentId:id,expectedRevision:document.value.revision,text:sourceDraft.value});
    project.value=updated;selectDocument(updated.documents.find(d=>d.id===id));
    saveConfirmation.value=`Neues Original gespeichert um ${new Date().toLocaleTimeString('de-DE',{hour:'2-digit',minute:'2-digit'})}`;
    await loadSuggestions();
    sourceStructure.value=null;
    try {const structure=await invoke<SourceStructure>('get_source_structure',{documentId:id});if(structure && Array.isArray(structure.entries) && Array.isArray(structure.warnings))sourceStructure.value=structure;} catch(e){structureError.value=String(e);}
  } catch(e){showError(e);} finally {saving.value=false;}
}
function showError(e: unknown) { error.value = String(e); }
async function action(fn: () => Promise<void>) {
  if (busy.value || blocksWorking.value || charactersWorking.value) return;
  busy.value = true;
  const before = `${project.value?.path}/${selectedId.value}`;
  try {
    await flush(); await saveCursor(); await fn();
    if (before !== `${project.value?.path}/${selectedId.value}`) {if(document.value) {await loadSuggestions();await restoreCursor();} await loadProjects();}
  } catch (e) { showError(e); } finally { busy.value = false; }
}
async function quickStart() { await action(async () => loadProject(await invoke<Project>('quick_start'))); }
async function openProject() {
  await action(async () => {
    const path = await open({ directory: true, multiple: false, title: 'Projektordner mit project.sqlite3 öffnen' });
    if (typeof path === 'string') {loadProject(await invoke<Project>('open_project', { path }));projectsVisible.value=false;}
  });
}
async function createProject() {
  await action(async()=>{
    loadProject(await invoke<Project>('create_text_project',{name:title.value.trim() || automaticProjectName.value,text:paste.value,author:importAuthor.value,sourceCitation:importSourceCitation.value,publicationYear:yearValue(importPublicationYear.value)}));
    modal.value=null;projectsVisible.value=false;paste.value='';resetImportMetadata();
  });
}
async function importFile() {
  if(workspaceMode.value!=='edit') return;
  await action(async () => {
    const path = await open({ multiple: false, title: 'PDF, EPUB oder UTF-8-Text importieren', filters: [{ name: 'PDF, EPUB und Textdateien', extensions: ['pdf','txt','epub'] }] });
    if (typeof path === 'string') { loadProject(await invoke<Project>('import_txt', { path }), true);projectsVisible.value=false;await loadProjects(); }
  });
}
async function importPaste() {
  await action(async () => {
    loadProject(await invoke<Project>('import_text', { title: title.value, text: paste.value, author:importAuthor.value, sourceCitation:importSourceCitation.value, publicationYear:yearValue(importPublicationYear.value) }), true);
    modal.value = null; paste.value = '';resetImportMetadata();
  });
}
function yearValue(value:string|number){const clean=String(value).trim();return clean===''?null:Number(clean);}
function resetImportMetadata(){importAuthor.value='';importSourceCitation.value='';importPublicationYear.value='';}
const metadataDirty=computed(()=>Boolean(document.value) && (metadataAuthor.value!==(document.value?.author??'') || metadataSourceCitation.value!==(document.value?.sourceCitation??'') || metadataPublicationYear.value!==(document.value?.publicationYear==null?'':String(document.value.publicationYear))));
async function saveMetadata(){if(!document.value || !metadataDirty.value)return;await action(async()=>{const id=document.value!.id;project.value=await invoke<Project>('save_document_metadata',{documentId:id,author:metadataAuthor.value,sourceCitation:metadataSourceCitation.value,publicationYear:yearValue(metadataPublicationYear.value)});});}
async function loadFigureScriptPreference(){
 const id=selectedId.value;if(!id)return;
 const state=await invoke<FigureScriptState>('get_figure_script',{documentId:id});
 if(selectedId.value===id && state?.selectedView)spellingView.value=state.selectedView;
}
async function chooseSpellingView(view:'text'|'script'){
 spellingView.value=view;
 try{await invoke('set_figure_script_view',{documentId:selectedId.value,view});}catch(e){showError(e);}
 if(view==='text')await showFocusedTextRange();
}
async function switchDocument(d: Document) { await action(async () => {selectDocument(d);if(workspaceMode.value==='spelling')await loadFigureScriptPreference();}); }
function showModal(kind: 'paste' | 'project') {
  title.value = kind === 'paste' ? 'Neues Dokument' : '';
  modal.value = kind;
}
async function loadSuggestions() {
  const docId = selectedId.value;
  if (!docId) return;
  const result = await invoke<Suggestion[]>('list_suggestions', { documentId: docId });
  if (selectedId.value === docId) suggestions.value = result;
  await loadChanges();
}
function closeSettings() {settingsVisible.value=false;themePreview.value=null;void blockEditor.value?.refreshVoices().catch(showError);}
async function showSettings() {
 settingsTab.value='overview';
  await action(async () => { settings.value = await invoke<Settings>('get_settings'); settingsVisible.value = true; });
}
async function showBlockSettings() {
 if(busy.value) return;settingsTab.value='tts';busy.value=true;try {settings.value=await invoke<Settings>('get_settings');settingsVisible.value=true;} catch(e) {showError(e);} finally {busy.value=false;}
}
async function goToSpelling() {
  focusedTextRange.value=null;
  if(originalDirty.value){await saveOriginal();if(originalDirty.value)return;}
  await action(async () => { workspaceMode.value = 'spelling'; await Promise.all([loadSuggestions(),loadFigureScriptPreference()]); await restoreCursor(); });
}
async function showFocusedTextRange(){const range=focusedTextRange.value;if(!range || spellingView.value!=='text')return;await nextTick();const from=utf16Offset(draft.value,range.startByte),to=utf16Offset(draft.value,range.endByte);selection.value={from,to};editor.value?.select(from,to);}
async function goToSpellingRange(range:{startByte:number;endByte:number}){await goToSpelling();focusedTextRange.value=range;await showFocusedTextRange();}
async function checkSpelling(grammar = false) {
  if(sourceMode.value) {await goToSpelling();return;}
  const range=editor.value?.selectionRange?.() ?? {...selection.value};
  selection.value=range;
  const hasSelection=range.from!==range.to;
  const startByte=hasSelection ? new TextEncoder().encode(draft.value.slice(0,range.from)).length : null;
  const endByte=hasSelection ? new TextEncoder().encode(draft.value.slice(0,range.to)).length : null;
  await action(async () => {
    workspaceMode.value='spelling'; selectedMarks.value=[];
    analysisMessage.value = `${grammar ? 'Grammatik' : 'Rechtschreibung'}: ${hasSelection ? 'markierte Passage' : 'gesamtes Dokument'} wird geprüft …`;
    try {
      suggestions.value = await invoke<Suggestion[]>('check_spelling', { documentId: selectedId.value, startByte, endByte, grammar });
      analysisMessage.value = suggestions.value.filter(s => s.status === 'pending').length ? 'Prüfung abgeschlossen. Entscheide über jeden Vorschlag.' : 'Prüfung abgeschlossen: keine neuen Korrekturen vorgeschlagen.';
    } catch (e) { analysisMessage.value = ''; throw e; }
  });
}
async function decide(suggestion: Suggestion, accept: boolean) {
  await action(async () => {
    const result = await invoke<DecisionResult>('decide_suggestion', { suggestionId: suggestion.id, accept });
    project.value = result.project;
    selectDocument(result.project.documents.find(d => d.id === result.documentId));
    suggestions.value = result.suggestions;
    await loadChanges(); await restoreCursor();
  });
}
function locate(suggestion: Suggestion) {
  if (suggestion.status !== 'pending' || dirty.value) return;
  const prefix = new TextEncoder().encode(draft.value).slice(0, suggestion.startByte);
  const start = new TextDecoder().decode(prefix).length;
  editor.value?.select(start, start + suggestion.oldText.length);
  selectedMarks.value=[`s:${suggestion.id}`];
}
function shortcut(event: KeyboardEvent) {
  if(workspaceMode.value==='blocks' && (event.metaKey || event.ctrlKey) && event.key.toLowerCase()==='s') {event.preventDefault();void blockEditor.value?.flushPending().catch(showError);}
  if(!sourceMode.value && (workspaceMode.value==='edit' || workspaceMode.value==='spelling') && (event.metaKey || event.ctrlKey) && event.key.toLowerCase()==='f' && document.value && !settingsVisible.value && !modal.value && !projectsVisible.value && !exportVisible.value) {
    event.preventDefault();event.stopImmediatePropagation();void showSearch();
  }
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's' && (workspaceMode.value==='edit' || workspaceMode.value==='spelling')) {
    if(settingsVisible.value || modal.value || projectsVisible.value || exportVisible.value || pdfCleanupVisible.value) return;
    event.preventDefault(); void manualSave();
  }
  const target=event.target as HTMLElement;
  if(!sourceMode.value && (workspaceMode.value==='edit' || workspaceMode.value==='spelling') && document.value && !settingsVisible.value && !modal.value && !projectsVisible.value && !exportVisible.value && (event.metaKey || event.ctrlKey) && target.closest?.('.annotated-editor') && (event.key.toLowerCase()==='z' || (!event.metaKey && event.key.toLowerCase()==='y'))) {
    event.preventDefault(); event.stopImmediatePropagation();
    const redo=event.shiftKey || event.key.toLowerCase()==='y';
    if(!busy.value && (redo ? historyStatus.value.canRedo && !dirty.value : dirty.value || historyStatus.value.canUndo)) void moveHistory(redo);
  }
  if (event.key === 'Escape'  && !busy.value && !settingsVisible.value) { modal.value = null; projectsVisible.value=false;exportVisible.value=false;pdfCleanupVisible.value=false;searchVisible.value=false;error.value = ''; }
}
onMounted(async () => {
  window.addEventListener('keydown', shortcut, true);
  if (!isTauri()) return;
  busy.value = true;
  try {
    unlisten = await getCurrentWindow().onCloseRequested(async event => {
      event.preventDefault();
      busy.value = true;
    try { await settingsEditor.value?.flush(); settingsEditor.value?.guardClose(); characterEditor.value?.flushPending(); figureScriptEditor.value?.flushPending(); await blockEditor.value?.flushPending(); await flush(); await saveCursor(); await getCurrentWindow().destroy(); }
      catch (e) { showError(e); busy.value = false; }
    });
    try {
      const restored = await invoke<Project | null>('restore_project');
      if (restored) { loadProject(restored); await loadSuggestions(); await restoreCursor(); }
      else projectsVisible.value=true;
    } catch(e) { showError(e);projectsVisible.value=true; }
    try { settings.value = await invoke<Settings>('get_settings'); } catch(e) { showError(e); }
    await loadProjects();
  } catch (e) { showError(e); }
  finally { busy.value = false; }
});
onUnmounted(() => { window.removeEventListener('keydown', shortcut, true); unlisten?.(); if (timer) clearTimeout(timer); if(cursorTimer) clearTimeout(cursorTimer); });
watch(selectedId,()=>{scriptFigureFilter.value='';scriptFigureList.value=[];},{flush:'sync'});
</script>

<template>
  <div class="studio" :data-theme="themePreview?.theme ?? settings.theme ?? 'paper'" :style="themeVariables(themePreview ?? settings)">
    <header v-show="!settingsVisible" class="topbar">
      <a class="brand" href="#" @click.prevent><span class="brand-mark" aria-hidden="true">p<span>˙</span></span><span>Page <em>Reader</em></span></a>
      <span class="edition">Lokale Werkstatt <span class="dot"></span> 0.21</span><span v-if="project && !projectsVisible" class="current-workspace">{{ {edit:'Text & Import',spelling:'Textprüfung',characters:'Figuren & Stimmen',blocks:'Blöcke & Stimmen',timeline:'Timeline & Export'}[workspaceMode] }}</span>
      <div class="project-actions">
        <button class="config-button" :disabled="locked || !isTauri()" @click="showSettings"><span aria-hidden="true">⚙</span> Einstellungen</button>
        <button :disabled="locked || !isTauri()" @click="showModal('project')">Neues Projekt</button>
        <button class="projects-button" :disabled="locked || !isTauri()" @click="showProjects">Projekte <span aria-hidden="true">▤</span></button><button v-if="project" class="export-button" :disabled="locked || saving" @click="exportVisible=true">Exportieren <span aria-hidden="true">↗</span></button>
      </div>
    </header>

    <nav v-show="!settingsVisible" class="main-tabs" aria-label="Hauptbereiche"><button :aria-current="projectsVisible ? 'page' : undefined" :disabled="locked" @click="showProjects">Projekte</button><span v-if="project" class="current-project" :title="projectLabel">{{ projectLabel }}</span><button v-if="project && projectsVisible" class="return-workspace" :disabled="locked" @click="projectsVisible=false">Zurück zur Arbeit</button>        <nav v-if="project && !projectsVisible" class="workflow-nav" aria-label="Arbeitsschritte"><button :class="{ current: workspaceMode === 'edit' }" :disabled="locked" @click="leaveBlocks('edit')"><span>01</span> Text & Import</button><button :class="{ current: workspaceMode === 'spelling' }" :disabled="locked || !document" @click="goToSpelling"><span>02</span> Textprüfung</button><button :class="{current:workspaceMode==='characters'}" :disabled="locked || !document" @click="goToCharacters"><span>03</span> Figuren & Stimmen</button><button :class="{current:workspaceMode==='blocks'}" :disabled="locked || !document" @click="goToBlocks"><span>04</span> Blöcke & Stimmen</button><button :class="{current:workspaceMode==='timeline'}" :disabled="locked || !document" @click="goToTimeline"><span>05</span> Timeline & Export</button></nav></nav>
    <template v-if="!project && !projectsVisible && !settingsVisible">
      <main class="welcome">
        <div class="welcome-copy"><span class="eyebrow">Vom Text zur Stimme</span><h1>Jede Geschichte<br>beginnt mit <em>Worten.</em></h1>
          <p>Ein ruhiger Ort für dein nächstes Hörbuch.<br>Importiere deinen Text und entwickle die Lesefassung.<br>Das Original bleibt sicher erhalten.</p>
          <div class="welcome-actions"><button class="primary" :disabled="locked || !isTauri()" @click="showModal('project')">Text als Projekt <span aria-hidden="true">→</span></button><span>Text einfügen und direkt loslegen</span></div><button class="welcome-projects" :disabled="locked || !isTauri()" @click="showProjects">Gespeicherte Projekte öffnen ({{ projectList.length }})</button><button class="quick-start-link" :disabled="locked || !isTauri()" @click="quickStart">Leeres Projekt starten</button>
          <p v-if="!isTauri()" class="browser-note">Desktop-App starten: <code>npm run tauri dev</code><br>Projektdaten werden im Rust-Backend gespeichert.</p>
        </div>
        <div class="book-art" aria-hidden="true"><div class="book-page"><span>Page Reader / 01</span><div class="art-rule"></div><p>Am Anfang<br>war die<br><i>Geschichte.</i></p><div class="art-lines"><b></b><b></b><b></b><b></b></div><span class="page-number">— 1 —</span></div><span class="art-caption">Dein Original · Deine Lesefassung</span></div>
        <div class="welcome-footer"><span>01 &nbsp; Text importieren</span><span>02 &nbsp; Lesefassung bearbeiten</span><span class="future">03 &nbsp; Figuren & Stimmen</span></div>
      </main>
    </template>

    <div v-if="project" v-show="!projectsVisible && !settingsVisible" ref="workspaceHost" class="workspace">
      <aside v-if="workspaceMode==='edit' || workspaceMode==='spelling'" class="library" :style="libraryCollapsed ? undefined : {width:`${libraryWidth}px`}" :class="{collapsed:libraryCollapsed}" aria-label="Werkzeuge für dieses Blatt"><button class="library-toggle" :aria-expanded="!libraryCollapsed" :aria-label="libraryCollapsed ? 'Werkzeugleiste einblenden' : 'Werkzeugleiste ausblenden'" :title="libraryCollapsed ? 'Werkzeugleiste einblenden' : 'Werkzeugleiste ausblenden'" @click="toggleLibrary">{{ libraryCollapsed ? '›' : '‹' }}</button><div class="library-content" v-show="!libraryCollapsed">
        <span class="eyebrow">{{ workspaceMode==='edit' ? 'TEXT & IMPORT' : 'TEXTPRÜFUNG' }}</span><h2>{{ document?.title || projectLabel }}</h2>
        <nav v-if="document && workspaceMode==='spelling' && spellingView==='script' && scriptFigureList.length" class="script-figures" aria-label="Figuren im Skript"><div class="library-heading"><span>FIGUREN</span><span>{{ scriptFigureList.length.toString().padStart(2, '0') }}</span></div><button type="button" :class="{active:!scriptFigureFilter}" :aria-pressed="!scriptFigureFilter" @click="scriptFigureFilter=''"><span>Alle anzeigen</span></button><button v-for="figure in scriptFigureList" :key="figure.name" type="button" :class="{active:scriptFigureFilter===figure.name}" :aria-pressed="scriptFigureFilter===figure.name" @click="scriptFigureFilter=scriptFigureFilter===figure.name?'':figure.name"><span>{{ figure.name==='?'?'Sprecher offen':figure.name }}</span><small>{{ figure.count }}</small></button></nav>
        <div class="library-heading"><span>DOKUMENTE</span><span>{{ project.documents.length.toString().padStart(2, '0') }}</span></div>
        <button v-for="(d, i) in project.documents" :key="d.id" class="document-link" :class="{ active: d.id === selectedId }" :disabled="locked" @click="switchDocument(d)"><span class="doc-number">{{ (i + 1).toString().padStart(2, '0') }}</span><span>{{ d.title }}</span></button>
        <p v-if="!project.documents.length" class="library-empty">Deine Texte erscheinen hier.</p>
        <section v-if="sourceMode" class="translation-tools" aria-label="Original übersetzen"><span class="eyebrow">GESAMTES ORIGINAL ÜBERSETZEN</span><p>Die Übersetzung ersetzt nichts automatisch. Sie erscheint zuerst als Entwurf und wird erst mit „Als neues Original speichern“ übernommen.</p><button :disabled="locked || !providerConfigured" @click="translateOriginal('Englisch')">Englisch → Deutsch</button><button :disabled="locked || !providerConfigured" @click="translateOriginal('Französisch')">Französisch → Deutsch</button><small v-if="!providerConfigured">Dafür zuerst einen LLM-Anbieter in der Konfiguration einrichten.</small><small v-if="translationMessage" role="status">{{ translationMessage }}</small></section>
        <section v-if="sourceMode" class="source-metadata" aria-label="Angaben zur Textquelle"><span class="eyebrow">QUELLE DES ORIGINALS</span><label for="source-author">Autor</label><input id="source-author" v-model="metadataAuthor" maxlength="300"><label for="source-citation">Quellennachweis</label><input id="source-citation" v-model="metadataSourceCitation" maxlength="2000"><label for="source-year">Jahr</label><input id="source-year" v-model="metadataPublicationYear" type="number" min="0" max="9999"><button :disabled="locked || !metadataDirty" @click="saveMetadata">Quellenangaben speichern</button></section>
        <nav v-if="document && (workspaceMode==='edit' || workspaceMode==='spelling')" class="text-navigation" aria-label="Textnavigation">
          <template v-if="sourceMode && sourceStructure?.kind==='pages' && sourceStructure.entries.length"><label>Seiten · {{ sourceStructure.entries.length }}<select aria-label="Originalabschnitt auswählen" :disabled="locked || sourceDraft!==null" @change="goToSection(Number(($event.target as HTMLSelectElement).value))"><option v-for="(section,index) in sourceStructure.entries" :key="index" :value="index">{{ index+1 }} · {{ section.label }}</option></select></label></template><small v-if="structureError">{{ structureError }}</small><small v-for="warning in sourceStructure?.warnings ?? []" :key="warning">{{ warning }}</small><template v-if="chapterList.length"><span>Kapitel · {{ chapterList.length }}</span><button :disabled="locked || currentChapter===0" aria-label="Vorheriges Kapitel" @click="goToChapter(currentChapter-1)">←</button><select aria-label="Kapitel auswählen" :value="currentChapter" :disabled="locked" @change="goToChapter(Number(($event.target as HTMLSelectElement).value))"><option v-for="(chapter,index) in chapterList" :key="`${chapter.from}-${chapter.label}`" :value="index">{{ index+1 }} · {{ chapter.label }}</option></select><button :disabled="locked || currentChapter>=chapterList.length-1" aria-label="Nächstes Kapitel" @click="goToChapter(currentChapter+1)">→</button></template><span>Absätze · {{ paragraphList.length }}</span><button :disabled="locked || currentParagraph===0" aria-label="Vorheriger Absatz" @click="goToParagraph(currentParagraph-1)">←</button>
          <select aria-label="Absatz auswählen" :value="currentParagraph" :disabled="locked || !paragraphList.length" @change="goToParagraph(Number(($event.target as HTMLSelectElement).value))"><option v-for="(p,index) in paragraphList" :key="index" :value="index">{{ index+1 }} · {{ p.label }}</option></select>
          <button :disabled="locked || currentParagraph>=paragraphList.length-1" aria-label="Nächster Absatz" @click="goToParagraph(currentParagraph+1)">→</button>
          <button v-if="!sourceMode" class="search-button" :aria-expanded="searchVisible" :disabled="locked" @click="searchVisible ? searchVisible=false : showSearch()">Suchen <kbd>⌘/Ctrl F</kbd></button>
        </nav>
        <div v-if="workspaceMode==='edit'" class="import-actions"><button :disabled="locked" @click="importFile"><span aria-hidden="true">＋</span> PDF / TXT / EPUB importieren</button><button :disabled="locked" @click="showModal('project')"><span aria-hidden="true">↳</span> Text als neues Projekt</button></div>
      </div></aside>
      <ResizeHandle v-if="(workspaceMode==='edit' || workspaceMode==='spelling') && !libraryCollapsed" v-model="libraryWidth" :min="160" :max="libraryMax" label="Breite der Werkzeugleiste" />
      <main class="writing-room">

        <div v-if="(workspaceMode==='edit' || workspaceMode==='spelling')" class="workspace-bar"><span><span class="dot"></span> {{ workspaceMode === 'spelling' ? 'Original, Änderungen & Hörbuch-Skript' : 'Originaltext · Grundlage des Projekts' }}</span><div><div v-if="workspaceMode==='spelling'" class="spelling-view-switch" role="group" aria-label="Ansicht der Textprüfung"><button :aria-pressed="spellingView==='text'" :disabled="locked" @click="chooseSpellingView('text')">Original & Änderungen</button><button :aria-pressed="spellingView==='script'" :disabled="locked" @click="chooseSpellingView('script')">Figuren-Skript</button></div><button v-if="!sourceMode && spellingView==='text' && document?.sourcePath.toLowerCase().endsWith('.pdf')" class="pdf-cleanup-button" :disabled="locked" @click="showPdfCleanup">PDF-Kopf-/Fußzeilen</button><button v-if="document && !sourceMode && spellingView==='text'" class="undo-button" :disabled="locked || saving || (!dirty && !historyStatus.canUndo)" title="Letzte Textänderung rückgängig machen · ⌘/Ctrl Z" @click="moveHistory(false)">↶ Rückgängig</button><button v-if="document && !sourceMode && spellingView==='text'" class="redo-button" :disabled="locked || saving || dirty || !historyStatus.canRedo" title="Textänderung wiederholen · ⇧⌘/Ctrl Z" @click="moveHistory(true)">↷ Wiederholen</button><button v-if="document && !sourceMode && spellingView==='text'" :disabled="locked" :aria-pressed="originalVisible" @click="originalVisible = !originalVisible">{{ originalVisible ? 'Original ausblenden' : 'Original vergleichen' }}</button><button v-if="document && (sourceMode || spellingView==='text')" class="save-button" :disabled="locked || saving || (sourceMode && !originalDirty)" :title="sourceMode ? 'Speichert diesen Stand als neue Originalfassung. Die importierte Quelldatei bleibt archiviert.' : 'Autosave ist aktiv. Hier kannst du jederzeit ausdrücklich speichern.'" @click="manualSave">{{ saving ? 'Speichert …' : sourceMode ? 'Als neues Original speichern' : 'Speichern' }} <kbd>⌘/Ctrl S</kbd></button></div></div>

        <section v-if="searchVisible && document" class="text-search-panel" aria-label="Text und Änderungen suchen">
          <form @submit.prevent="runSearch"><label for="text-search">Im Projekt suchen</label><input id="text-search" v-model="searchQuery" type="search" maxlength="200" placeholder="Wort oder Formulierung …"><select v-model="changesOnly" aria-label="Suchbereich"><option :value="false">Aktuelle Texte</option><option :value="true">Änderungen & frühere Versionen</option></select><label class="case-sensitive"><input v-model="caseSensitive" type="checkbox"> Groß-/Kleinschreibung</label><button class="primary" :disabled="locked || !searchQuery.trim()">Suchen</button><button type="button" aria-label="Suche schließen" @click="searchVisible=false">×</button></form>
          <p v-if="searchStale" class="search-warning" role="status">Text oder Suchkriterien geändert. Bitte erneut suchen.</p><p v-else-if="searchMessage" role="status">{{ searchMessage }}</p>
          <div v-if="searchResults" class="search-results"><button v-for="(hit,index) in searchResults.hits" :key="index" class="search-hit" :disabled="locked || searchStale" @click="jumpToHit(hit)"><strong>{{ hit.title }} · Revision {{ hit.revision }} ↗</strong><span>{{ hit.context }}</span><small v-if="hit.changeId">Früher: {{ hit.versions[0]?.text || '∅' }} → Aktuell: {{ hit.versions[hit.versions.length-1]?.text || '∅ gelöscht' }} · Alle {{ hit.versions.length }} Versionen rechts anzeigen</small></button></div>
        </section>
        <div v-if="sourceMode" class="original-edit-note"><div><strong>Diese Seite ist dein Original.</strong><p>Änderungen werden nach deiner Bestätigung zur neuen Grundlage für Textprüfung, Figuren und Blöcke. Die importierte PDF-, EPUB- oder TXT-Datei bleibt separat im Projektarchiv erhalten.</p></div><button v-if="originalDirty" @click="sourceDraft=null">Änderungen verwerfen</button></div>
        <div v-if="document && (workspaceMode==='edit' || (workspaceMode==='spelling' && spellingView==='text'))" class="editor-area" :class="{ comparing: originalVisible }">
          <article class="manuscript compact-manuscript"><header class="document-caption"><span>{{ sourceMode ? `Originalfassung${originalDirty ? ' · geändert' : ''}` : `Hörbuchfassung · Revision ${document.revision}` }}</span><h1>{{ document.title }}</h1></header><AnnotatedEditor ref="editor" :model-value="displayText" :document-id="`${project.path}/${selectedId}/${sourceMode ? 'original' : 'working'}`" :marks="marks" :style="editorStyle" :disabled="locked" @input="edit" @selection="updateSelection" @mark="chooseMarks" @check="checkSpelling" @error="showError" /></article>
          <article v-if="originalVisible" class="original manuscript"><span class="eyebrow">AKTUELLE ORIGINALFASSUNG</span><h2>{{ document.title }}</h2><div class="title-rule"></div><pre>{{ document.originalText }}</pre><span class="source-label">Quelldatei archiviert · {{ document.sourcePath }}</span></article>
          <aside v-if="workspaceMode === 'spelling'" class="suggestions-panel" aria-label="Korrekturvorschläge">
            <div class="suggestions-header"><span class="eyebrow">PRÜFEN & ENTSCHEIDEN</span><h2>Textprüfung</h2><p>Deine Lesefassung ändert sich erst, wenn du einen Vorschlag annimmst.</p></div>
            <template v-if="!providerConfigured"><div class="provider-notice"><h3>KI-Anbieter einrichten</h3><p>Trage API-Basis-URL und Modell in den Einstellungen ein. Ein lokaler Anbieter ist ebenfalls möglich.</p><button class="primary" :disabled="locked" @click="showSettings">Einstellungen öffnen</button></div></template>
            <template v-else><div class="analysis-controls"><span>{{ settings.providerName }} · {{ settings.model }}</span><small>Geprüft wird: <strong>{{ scopeLabel }}</strong>. Ohne Markierung wird der gesamte Text verarbeitet. Diese Texte werden an {{ settings.baseUrl }} gesendet.</small><button class="primary" :disabled="locked || !draft.trim()" @mousedown.prevent @click="checkSpelling(false)">{{ locked ? 'Bitte warten …' : `Rechtschreibung: ${checkScope} prüfen` }}</button><button :disabled="locked || !draft.trim()" @mousedown.prevent @click="checkSpelling(true)">Grammatik: {{ checkScope }} prüfen</button></div></template>
            <p v-if="analysisMessage" class="analysis-message" role="status">{{ analysisMessage }}</p>
            <div class="mark-legend"><span class="mark-red">Fehler</span><span class="mark-green">Aktuelle Version</span><span class="mark-orange">Mehrere Versionen</span></div>
            <section v-if="selectedMarks.length" class="word-details"><div class="suggestions-heading"><strong>Möglichkeiten zur Textstelle</strong><button @click="selectedMarks=[]">Alle anzeigen</button></div>
              <article v-for="change in focusedChanges" :key="change.id" class="version-card"><h3>{{ change.versions.length > 2 ? 'Verschiedene Versionen' : 'Neueste Änderung' }}</h3><div v-for="(version,index) in change.versions" :key="`${version.revision}-${index}`" class="text-version"><small>Revision {{ version.revision }} · {{ index === change.versions.length-1 ? 'Aktuell' : 'Frühere Fassung' }}</small><pre>{{ version.text || '∅ Gelöschter Text' }}</pre><button v-if="index !== change.versions.length-1" :disabled="locked || dirty" @click="restoreVersion(change,index)">Diese Version übernehmen</button></div></article>
            </section>
            <div class="suggestions-heading"><span>{{ pendingCount }} offene Vorschläge</span><small v-if="dirty">Speichern vor Entscheidung</small></div>
            <div class="suggestion-list"><article v-for="suggestion in shownSuggestions" :key="suggestion.id" class="suggestion-card" :class="suggestion.status"><div class="suggestion-status"><span>{{ statusLabels[suggestion.status] }}</span><button v-if="suggestion.status === 'pending'" :disabled="locked || dirty" @click="locate(suggestion)">Textstelle zeigen ↗</button></div><del>{{ suggestion.oldText }}</del><ins>{{ suggestion.proposedText }}</ins><p>{{ suggestion.rationale }}</p><small>{{ suggestion.providerName }} · {{ suggestion.model }}</small><p v-if="suggestion.status === 'review_required'" class="anchor-warning">Text geändert. Für eine sichere Zuordnung bitte erneut prüfen.</p><div v-if="suggestion.status === 'pending' || suggestion.status === 'review_required'" class="decision-actions"><button :disabled="locked || suggestion.status !== 'pending' || dirty" @click="decide(suggestion, true)">Annehmen</button><button :disabled="locked" @click="decide(suggestion, false)">Ablehnen</button></div></article><p v-if="!shownSuggestions.length && !focusedChanges.length" class="suggestion-empty">Nach der Prüfung erscheinen hier Korrekturen mit Begründung.</p></div>
          </aside>
        </div>
        <FigureScriptWorkspace ref="figureScriptEditor" v-if="document && workspaceMode==='spelling'" v-show="spellingView==='script'" :key="`${project.path}/${selectedId}`" :document-id="selectedId" :revision="document.revision" :text="draft" :original-text="document.originalText" :settings="settings" :save-text="saveFigureScriptText" :focus-range="focusedTextRange" v-model:figure-filter="scriptFigureFilter" @figures="scriptFigureList=$event" @busy="scriptWorking=$event" @error="showError" />
        <div v-else-if="!document" class="empty-document"><span class="empty-symbol" aria-hidden="true">¶</span><span class="eyebrow">DEIN ERSTES DOKUMENT</span><h1>Gib deiner Geschichte<br>einen Anfang.</h1><p>Importiere eine PDF mit Text oder eine UTF-8-Textdatei oder ein EPUB, oder füge Text ein.</p><div><button class="primary" :disabled="locked" @click="importFile">PDF / TXT / EPUB importieren <span aria-hidden="true">↑</span></button><button :disabled="locked" @click="showModal('paste')">Text einfügen</button></div><small>Originale werden separat archiviert. Maximal 20 MiB pro Text.</small></div>
        <CharacterWorkspace ref="characterEditor" v-if="document && workspaceMode==='characters'" :key="`${project.path}/${selectedId}`" :document-id="selectedId" :settings="settings" @busy="charactersWorking=$event" @error="showError" @settings="showBlockSettings" />
        <BlockWorkspace ref="blockEditor" v-if="document && workspaceMode==='blocks'" :key="`${project.path}/${selectedId}`" :document-id="selectedId" :title="document.title" :settings="settings" @busy="blocksWorking=$event" @error="showError" @edit-text="goToSpellingRange" @settings="showBlockSettings" @characters="goToCharacters" />
        <TimelineWorkspace v-if="document && workspaceMode==='timeline'" :key="`${project.path}/${selectedId}`" :document-id="selectedId" :title="document.title" :book-name="projectLabel || document.title" @busy="timelineWorking=$event" @error="showError" @blocks="goToBlocks" />
        <div v-if="document && workspaceMode==='spelling'" class="next-step"><div><span class="eyebrow">NÄCHSTER SCHRITT</span><p>Lesefassung geprüft? Lege zuerst deine Figuren und Stimmen an.</p></div><button class="primary" :disabled="locked" @click="goToCharacters">Weiter zu Figuren & Stimmen →</button></div>
        <div v-if="document && workspaceMode === 'edit'" class="next-step"><div><span class="eyebrow">NÄCHSTER SCHRITT</span><p>{{ originalDirty ? 'Speichere diesen Stand als neues Original und öffne danach die Hörbuchfassung.' : 'Original festgelegt? Prüfe und strukturiere jetzt die Hörbuchfassung.' }}</p></div><button class="primary" :disabled="locked" @click="goToSpelling">{{ originalDirty ? 'Original speichern & weiter' : 'Weiter zur Textprüfung' }} <span aria-hidden="true">→</span></button></div>
        <footer class="statusbar"><span role="status"><span class="dot" :class="{ unsaved: dirty || originalDirty }"></span> {{ saveLabel }}</span><span>{{ words.toLocaleString('de-DE') }} Wörter <span class="separator">/</span> {{ paragraphs }} Absätze <span class="separator">/</span> UTF-8</span></footer>
      </main>
    </div>

    <div v-if="exportMessage" class="export-notice" role="status"><span>{{ exportMessage }}</span><button aria-label="Exportbestätigung schließen" @click="exportMessage=''">×</button></div>
    <main v-if="projectsVisible && !settingsVisible" class="projects-page"><section class="dialog project-browser" aria-label="Projekte"><div class="dialog-heading"><span class="eyebrow">DEINE TEXTWERKSTATT</span><button :disabled="locked" aria-label="Projektliste schließen" @click="projectsVisible=false">×</button></div><h2>Deine Projekte.</h2><p>Lege ein Projekt an und importiere danach PDF, TXT, EPUB oder eingefügten Text. Jedes Projekt besitzt einen eigenen Ordner mit Originalen, Änderungen und Aufnahmen.</p><form class="new-project-form" @submit.prevent="createEmptyProject"><label for="new-project-name">Neues Projekt</label><input id="new-project-name" v-model="newProjectName" maxlength="64" placeholder="Projektname …" :disabled="locked" required><div class="project-browser-tools"><button class="primary" :disabled="locked || !newProjectName.trim()">Leeres Projekt anlegen</button><button type="button" :disabled="locked" @click="chooseNewParent">Speicherort wählen</button></div><small>{{ newProjectParent || 'Standard: eigener Ordner im lokalen App-Verzeichnis' }}</small></form><div v-if="project" class="project-import-strip"><strong>{{ projectLabel }}</strong><button :disabled="locked" @click="projectsVisible=false;leaveBlocks('edit')">Zu Text & Import</button></div><div class="project-browser-tools"><button class="primary" :disabled="locked" @click="showModal('project');projectsVisible=false">＋ Text als neues Projekt</button><button :disabled="locked" @click="openProject">Ordner öffnen</button><button :disabled="locked" @click="importProjectArchive">Projekt-ZIP importieren</button></div><section class="project-recent" aria-label="Zuletzt bearbeitete Projekte"><h3>Zuletzt bearbeitet</h3><div class="project-compact-grid"><button v-for="entry in recentProjects" :key="entry.path" class="project-compact" :disabled="locked || !entry.available" @click="chooseProject(entry.path)"><strong>{{ entry.name }}</strong><span>Erstellt {{ projectDate(entry.createdAt) }}</span><span>Bearbeitet {{ projectDate(entry.updatedAt) }}</span><span>Vertont {{ projectProgress(entry) }}</span></button></div></section>
      <section class="project-catalog" aria-label="Alle Projekte"><div class="project-catalog-heading"><h3>Alle Projekte</h3><span>{{ filteredProjects.length }} von {{ projectList.length }}</span></div><p class="project-progress-help">Vertont: ungefährer Anteil des Textes mit aktiver Aufnahme. „–“ bedeutet nicht verfügbar oder Textblöcke müssen synchronisiert werden.</p><div class="project-filters"><label>Titel<input id="project-search" v-model="projectSearch" type="search" placeholder="Projekt suchen"></label><label>Erstellt am<input v-model="projectCreatedFilter" type="date"></label><label>Bearbeitet am<input v-model="projectUpdatedFilter" type="date"></label><label>Vertonung<select v-model="projectProgressFilter"><option value="all">Alle</option><option value="incomplete">Unter 100 %</option><option value="complete">100 %</option><option value="unknown">Nicht verfügbar</option></select></label></div><div class="project-table-scroll"><table class="project-table"><thead><tr><th v-for="column in ([['name','Titel'],['createdAt','Erstellt'],['updatedAt','Zuletzt bearbeitet'],['voicedPercent','Vertont']] as const)" :key="column[0]" :aria-sort="projectSort===column[0]?(projectSortAscending?'ascending':'descending'):'none'"><button @click="sortProjects(column[0])">{{ column[1] }} <span aria-hidden="true">{{ projectSort===column[0]?(projectSortAscending?'↑':'↓'):'↕' }}</span></button></th><th>Aktionen</th></tr></thead><tbody><template v-for="entry in shownProjects" :key="entry.path"><tr><td><button class="project-table-name" :disabled="locked || !entry.available" :title="entry.path" @click="chooseProject(entry.path)">{{ entry.name }}</button><small v-if="!entry.available">Ordner nicht verfügbar</small></td><td>{{ projectDate(entry.createdAt) }}</td><td>{{ projectDate(entry.updatedAt) }}</td><td>{{ projectProgress(entry) }}</td><td><div class="project-row-actions"><button :disabled="locked || !entry.available" @click="renamePath=entry.path;renameName=entry.name">Umbenennen</button><button :disabled="locked || !entry.available" @click="showFolder(entry.path)">Ordner öffnen</button><button class="danger" :disabled="locked" @click="deleteEntry(entry)">Löschen</button></div></td></tr><tr v-if="renamePath===entry.path"><td colspan="5"><form class="rename-project-form" @submit.prevent="renameEntry"><input v-model="renameName" aria-label="Neuer Projektname" maxlength="64" required :disabled="locked"><button :disabled="locked || !renameName.trim()">Name speichern</button><button type="button" :disabled="locked" @click="renamePath=''">Abbrechen</button></form></td></tr></template></tbody></table></div><nav class="voice-pagination" aria-label="Projekt-Seiten"><label>Pro Seite <select v-model.number="projectPageSize"><option v-for="size in pageSizes" :key="size" :value="size">{{ size }}</option></select></label><button type="button" :disabled="projectPage===1" @click="projectPage--">← Zurück</button><span>Seite {{ projectPage }} von {{ projectPageCount }}</span><button type="button" :disabled="projectPage>=projectPageCount" @click="projectPage++">Weiter →</button></nav><p v-if="!filteredProjects.length" class="catalog-empty">{{ projectList.length ? 'Keine Projekte für diese Filter gefunden.' : 'Noch keine Projekte vorhanden.' }}</p></section></section></main>
    <div v-if="pdfCleanupVisible" class="overlay" @click.self="!locked && (pdfCleanupVisible=false)"><section class="dialog pdf-cleanup-dialog" role="dialog" aria-modal="true" aria-label="PDF-Kopf- und Fußzeilen"><div class="dialog-heading"><span class="eyebrow">PDF BEREINIGEN</span><button :disabled="locked" aria-label="PDF-Bereinigung schließen" @click="pdfCleanupVisible=false">×</button></div><h2>Kopf- und Fußzeilen ausblenden.</h2><p>Erkannte Zeilengruppen sind Vorschläge. Wähle nur die Zeilen aus, die nicht zum Hörbuchtext gehören. Alle passenden ganzen Zeilen werden aus der Lesefassung entfernt; das PDF-Original bleibt erhalten. Über „Rückgängig“ kannst du sie wiederherstellen. Vorhandene Blöcke müssen danach synchronisiert werden.</p><p v-if="pdfSelectedLine">Zusätzlich gesucht: „{{ pdfSelectedLine }}“</p><p v-else>Du kannst auch eine ganze Kopf- oder Fußzeile im Text markieren und diesen Dialog erneut öffnen.</p><div class="pdf-repeat-list"><article v-for="entry in pdfRepeats" :key="entry.id"><label><input v-model="pdfRepeatIds" type="checkbox" :value="entry.id" :disabled="locked"><span>{{ entry.label }}<small>{{ entry.origin }} · {{ entry.count }} passende Zeilen</small></span></label><details><summary>Fundstellen ansehen</summary><pre v-for="example in entry.examples" :key="example">{{ example }}</pre><small v-if="entry.count>entry.examples.length">{{ entry.count-entry.examples.length }} weitere Fundstellen</small></details></article></div><p v-if="!pdfRepeats.length">Keine wiederkehrenden Randzeilen erkannt. Markiere eine ganze störende Zeile im Text und öffne den Dialog erneut.</p><button class="primary" :disabled="locked || !pdfRepeatIds.length" @click="applyPdfCleanup">Ausgewählte Zeilen ausblenden</button></section></div>
    <div v-if="exportVisible && project" class="overlay" @click.self="!locked && (exportVisible=false)"><section class="dialog export-dialog" role="dialog" aria-modal="true" aria-label="Exportieren"><div class="dialog-heading"><span class="eyebrow">AKTUELLEN STAND MITNEHMEN</span><button :disabled="locked" aria-label="Export schließen" @click="exportVisible=false">×</button></div><h2>Deine Geschichte exportieren.</h2><p>Der aktuelle Entwurf wird vor dem Export gespeichert.</p><button class="export-choice export-text" :disabled="locked || !document" @click="exportCurrent(false)"><strong>Aktueller Text · TXT</strong><span>Die Lesefassung mit allen bereits übernommenen Änderungen. Zum Lesen, Teilen und Weiterverwenden.</span></button><button class="export-choice export-project" :disabled="locked" @click="exportCurrent(true)"><strong>Vollständiges Projekt · ZIP</strong><span>Originale, aktuelle Texte, Vorschläge, Änderungen, frühere Versionen, Blöcke, Figuren/Stimmen, Regie und Rückgängig-/Wiederholen-Verlauf. Über „Projekte → Projekt-ZIP importieren“ weiterarbeiten.</span></button><small>API-Keys und globale Anbietereinstellungen werden nicht exportiert.</small></section></div>
    <SettingsDialog ref="settingsEditor" :initial-tab="settingsTab" v-if="settingsVisible" :settings="settings" @close="closeSettings" @preview="themePreview=$event" @saved="settings = $event" />
    <div v-if="modal" class="overlay" @click.self="!locked && (modal = null)">
      <section class="dialog" role="dialog" aria-modal="true" :aria-label="modal === 'paste' ? 'Text importieren' : 'Projekt anlegen'">
        <div class="dialog-heading"><span class="eyebrow">{{ modal === 'paste' ? 'IMPORT' : 'NEUES PROJEKT' }}</span><button :disabled="locked" aria-label="Schließen" @click="modal = null">×</button></div>
        <h2>{{ modal === 'paste' ? 'Platz für deine Worte.' : 'Eine neue Geschichte.' }}</h2>
        <form @submit.prevent="modal === 'paste' ? importPaste() : createProject()"><label :for="'import-title'">{{ modal === 'paste' ? 'Dokumenttitel' : 'Projektname (optional)' }}</label><input id="import-title" v-model="title" :disabled="locked" :required="modal === 'paste'" maxlength="64" :placeholder="modal === 'project' ? automaticProjectName : undefined" autofocus>
          <template v-if="modal"><label for="import-author">Autor</label><input id="import-author" v-model="importAuthor" :disabled="locked" maxlength="300" placeholder="Name des Autors / der Autorin"><label for="import-source">Quellennachweis</label><input id="import-source" v-model="importSourceCitation" :disabled="locked" maxlength="2000" placeholder="Ausgabe, Verlag, URL oder andere Herkunft"><label for="import-year">Jahr</label><input id="import-year" v-model="importPublicationYear" :disabled="locked" type="number" min="0" max="9999" placeholder="z. B. 1925"><label for="paste-text">{{ modal === 'project' ? 'Dein Text' : 'Text' }}</label><textarea id="paste-text" v-model="paste" :disabled="locked" required placeholder="Füge deinen Text hier ein …" /><p>{{ modal === 'project' ? 'Der Text wird ein eigenes Projekt. Ohne Namen verwenden wir die erste Textzeile. Die erste Fassung wird archiviert.' : 'Dein eingefügter Text wird als erste Originalfassung archiviert und kann in Schritt 01 bewusst ersetzt werden.' }}</p></template>
          <button class="primary" :disabled="locked || !paste.trim() || (modal === 'paste' && !title.trim())">{{ locked ? 'Bitte warten …' : modal === 'paste' ? 'Text importieren' : 'Text als Projekt anlegen' }} <span aria-hidden="true">→</span></button>
        </form>
      </section>
    </div>
    <div v-if="error" class="error-overlay"><section class="error-dialog" role="alertdialog" aria-modal="true" aria-labelledby="error-title"><span class="eyebrow">AKTION NICHT ABGESCHLOSSEN</span><h2 id="error-title">Bitte prüfen</h2><p>{{ error }}</p><button class="primary" @click="error = ''">Verstanden</button></section></div>
  </div>
</template>
