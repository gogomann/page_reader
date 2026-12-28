<script setup lang="ts">
import {computed} from 'vue';
import type {SpeechBlock,SourceStructure} from './types';
import {bookMap} from './bookMap';
const props=defineProps<{blocks:SpeechBlock[];sections:SourceStructure['entries'];sectionKind?:SourceStructure['kind'];selectedId:string;visible:{start:number;end:number};disabled:boolean;notice?:string}>();
const emit=defineEmits<{choose:[block:SpeechBlock];navigate:[target:{block:SpeechBlock;offset:number}]}>();
const map=computed(()=>bookMap(props.blocks,props.sections));
const selectedIndex=computed(()=>Math.max(0,props.blocks.findIndex(b=>b.id===props.selectedId)));
const selected=computed(()=>props.blocks[selectedIndex.value]);

const activeTop=computed(()=>map.value.yAt(selected.value?.startByte ?? 0));
const activeHeight=computed(()=>Math.max(map.value.height*.004,map.value.yAt(selected.value?.endByte ?? 0)-activeTop.value));
const viewTop=computed(()=>map.value.yAt(props.visible.start));
const viewHeight=computed(()=>Math.max(map.value.height*.015,map.value.yAt(props.visible.end)-viewTop.value));
function click(event:MouseEvent) {if(props.disabled)return;const box=(event.currentTarget as SVGSVGElement).getBoundingClientRect();if(!box.height)return;const y=(event.clientY-box.top)/box.height*map.value.height;const block=map.value.blockAt(y);if(block)emit('navigate',{block,offset:map.value.byteAt(y)});}
function key(event:KeyboardEvent) {if(props.disabled)return;let index=selectedIndex.value;switch(event.key){case 'ArrowUp':index--;break;case 'ArrowDown':index++;break;case 'PageUp':index-=10;break;case 'PageDown':index+=10;break;case 'Home':index=0;break;case 'End':index=props.blocks.length-1;break;default:return;}event.preventDefault();const block=props.blocks[Math.max(0,Math.min(props.blocks.length-1,index))];if(block)emit('choose',block);}
function navigateSection(index:number){const section=props.sections[index],block=(section && props.blocks.find(item=>item.startByte<=section.startByte && item.endByte>section.startByte)) ?? props.blocks.find(item=>section && item.startByte>=section.startByte);if(section && block)emit('navigate',{block,offset:section.startByte});}
</script>
<template><aside class="book-map" aria-label="Buchübersicht"><div class="book-map-caption">BUCH<small v-if="notice" :title="notice" :aria-label="notice">?</small><span>{{ selectedIndex+1 }} / {{ blocks.length }}</span></div><label v-if="sections.length" class="book-map-sections">{{ sectionKind==='pages'?'Seite':'Kapitel' }}<select :aria-label="sectionKind==='pages'?'Seite auswählen':'Kapitel auswählen'" :disabled="disabled" @change="navigateSection(Number(($event.target as HTMLSelectElement).value))"><option v-for="(section,index) in sections" :key="`${section.startByte}-${section.label}`" :value="index">{{ index+1 }} · {{ section.label }}</option></select></label><svg role="slider" tabindex="0" aria-label="Position im Buch" aria-orientation="vertical" aria-valuemin="1" :aria-valuemax="Math.max(1,blocks.length)" :aria-valuenow="selectedIndex+1" :aria-valuetext="`Block ${selectedIndex+1} von ${blocks.length}`" :aria-disabled="disabled" :viewBox="`0 0 100 ${map.height}`" preserveAspectRatio="none" @click="click" @keydown="key"><path class="book-map-lines" :d="map.path" /><path v-for="(y,index) in map.dividers" :key="index" class="book-map-divider" :d="`M1 ${y}h98`" /><rect class="book-map-active" x="6" width="88" :y="activeTop-1" :height="activeHeight+2" rx="1" /><rect class="book-map-viewport" x="2" width="96" :y="viewTop-1" :height="viewHeight+2" rx="2" /><ellipse class="book-map-position" cx="95" :cy="activeTop" rx="2.5" :ry="map.height/250" /></svg></aside></template>
