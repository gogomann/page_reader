export interface Document {
  id: string;
  title: string;
  originalText: string;
  workingText: string;
  revision: number;
  sourcePath: string;
  sourceKind?: 'paste'|'txt'|'pdf'|'epub';
  author?: string;
  sourceCitation?: string;
  publicationYear?: number|null;
}
export interface Project {
  id: string;
  name: string;
  path: string;
  documents: Document[];
}
export type ThemePalette = Record<'background'|'paper'|'sidebar'|'ink'|'muted'|'line'|'accent'|'accentText'|'accentHover'|'button'|'buttonText'|'buttonHover'|'selectedBg'|'selectedText'|'error'|'success'|'versions',string>;
export interface LlmProfile {id:string;name:string;baseUrl:string;model:string;hasKey?:boolean}
export interface ThemeVersion {id:string;name:string;baseTheme:string}
export interface Settings {
  themeColors?:Record<string,Partial<ThemePalette>>;
  themeVersions?:ThemeVersion[];
  llmProfiles?:LlmProfile[];
  activeLlmProfileId?:string;
  ttsProfiles?:TtsProfile[];
  archivedTtsProfiles?:TtsProfile[];
  providerName: string;
  baseUrl: string;
  model: string;
  fontSize: number;
  lineHeight: number;
  hasApiKey: boolean;
  theme?: string;
  fontFamily?: string;
  tts?: { providerName: string; baseUrl: string; model: string; voiceId: string };
  hasTtsApiKey?: boolean;
}
export interface Suggestion {
  id: string;
  documentId: string;
  oldText: string;
  proposedText: string;
  rationale: string;
  status: 'pending' | 'accepted' | 'rejected' | 'review_required';
  startByte: number;
  endByte: number;
  providerName: string;
  model: string;
}
export interface DecisionResult { project: Project; suggestions: Suggestion[]; documentId: string }
export interface TextVersion { text: string; revision: number }
export interface TextChange { id: string; startByte: number; endByte: number; versions: TextVersion[] }
export interface EditorMark { id: string; from: number; to: number; color: 'red' | 'green' | 'orange'; label?:string }
export interface HistoryStatus { canUndo: boolean; canRedo: boolean; undoCount: number; redoCount: number }
export interface ProjectSummary { id:string; name:string; path:string; documentCount:number; createdAt:string; updatedAt:string; voicedPercent:number|null; available:boolean }

export interface CursorPosition { startByte:number; endByte:number }
export interface SearchHit { documentId:string; title:string; revision:number; startByte:number; endByte:number; context:string; changeId:string|null; versions:TextVersion[] }
export interface SearchResults { hits:SearchHit[]; truncated:boolean }

export interface CharacterVoice { id:string; name:string; provider:string; model:string; voiceId:string; direction?:string; voicePresetId?:string|null; pace:number; pauseMs:number }
export interface AudioCue {atByte:number;tag:string;provider:string;characterId:string|null}
export interface SpeechBlock { id:string; startByte:number; endByte:number; text:string; characterId:string|null; voice?:VoiceAssignment|null; cues?:AudioCue[]; direction:string; note?:string; pace:number; pauseMs:number; reviewRequired:boolean; excluded?:boolean }
export interface BlockWorkspace { generation:number; revision:number; currentRevision:number; stale:boolean; blocks:SpeechBlock[]; characters:CharacterVoice[]; canUndo:boolean; canRedo:boolean }
export interface FigureScriptState {sourceRevision:number;currentRevision:number;stale:boolean;selectedView:'text'|'script';blocks:import('./figureScript').FigureScriptBlock[]}

export interface AudioTake {id:string;blockId:string|null;voiceId:string;provider:string;createdAt:string;durationMs:number;current:boolean;active:boolean;input?:AudioInput;originalFormat?:string|null}
export interface SoundSnippet {id:string;blockId:string;position:'before'|'after';label:string;durationMs:number}
export interface TimelineClip {id:string;kind:'speech'|'sound';sourceId:string;blockId:string|null;startMs:number;durationMs:number;gainPercent:number;label:string;text:string;note:string;takeId:string|null}
export interface TtsProfile {id:string;name:string;adapter:'openai'|'openrouter'|'elevenlabs'|'omnivoice';baseUrl:string;model:string;voiceId:string;format:string;tags?:string[];hasKey?:boolean}
export interface AudioInput {provider:string;baseUrl:string;model:string;voiceId:string;text:string;direction:string;pace:number;pauseMs:number;profileId?:string;profileName?:string;format?:string;selection?:[number,number];scope?:string}

export interface SourceStructure {kind:'chapters'|'pages'|'paragraphs';entries:{label:string;startByte:number;endByte:number}[];warnings:string[]}

export interface LibraryVoice {profileId:string;voiceId:string;providerName:string;name:string;age:string;gender:string;description:string;available?:boolean|null}
export interface VoicePreset {id:string;profileId:string;voiceId:string;name:string;age:string;gender:string;instruction:string}
export interface VoiceSample {id:string;profileId:string;voiceId:string;createdAt:string;durationMs:number;input:AudioInput;originalFormat:string;presetId?:string|null}
export interface VoiceLibrary {sampleText:string;voices:LibraryVoice[];samples:VoiceSample[];presets:VoicePreset[]}
export interface VoiceAssignment {provider:string;providerName:string;model:string;voiceId:string;name:string;age:string;gender:string;description:string}
