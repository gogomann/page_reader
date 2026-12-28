<script setup lang="ts">
import {onUnmounted,ref} from 'vue';
const props=withDefaults(defineProps<{modelValue:number;min:number;max:number;label:string;reverse?:boolean}>(),{reverse:false});
const emit=defineEmits<{'update:modelValue':[width:number]}>();
const dragging=ref(false);let startX=0,startWidth=0;
function update(value:number) {emit('update:modelValue',Math.round(Math.max(props.min,Math.min(props.max,value))));}
function stop() {dragging.value=false;document.documentElement.classList.remove('resizing-panels');window.removeEventListener('pointermove',move);window.removeEventListener('pointerup',stop);window.removeEventListener('pointercancel',cancel);window.removeEventListener('keydown',escape);}
function move(event:PointerEvent) {if(dragging.value) {event.preventDefault();update(startWidth+(event.clientX-startX)*(props.reverse?-1:1));}}
function cancel() {update(startWidth);stop();}
function escape(event:KeyboardEvent) {if(event.key==='Escape') {event.preventDefault();cancel();}}
function begin(event:PointerEvent) {if(event.button!==0)return;event.preventDefault();stop();dragging.value=true;document.documentElement.classList.add('resizing-panels');startX=event.clientX;startWidth=props.modelValue;window.addEventListener('pointermove',move);window.addEventListener('pointerup',stop);window.addEventListener('pointercancel',cancel);window.addEventListener('keydown',escape);}
function key(event:KeyboardEvent) {let value:number;switch(event.key){case 'ArrowLeft':value=props.modelValue-(props.reverse?-1:1)*(event.shiftKey?40:10);break;case 'ArrowRight':value=props.modelValue+(props.reverse?-1:1)*(event.shiftKey?40:10);break;case 'Home':value=props.min;break;case 'End':value=props.max;break;default:return;}event.preventDefault();update(value);}
onUnmounted(stop);
</script>
<template><div class="panel-resizer" :class="{dragging}" role="separator" aria-orientation="vertical" tabindex="0" :aria-label="label" :aria-valuemin="min" :aria-valuemax="max" :aria-valuenow="modelValue" :aria-valuetext="`${modelValue} Pixel`" title="Ziehen oder Pfeiltasten · Umschalt für größere Schritte · Escape bricht Ziehen ab" @pointerdown="begin" @keydown="key"><span /></div></template>
