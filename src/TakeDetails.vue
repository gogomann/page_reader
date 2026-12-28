<script setup lang="ts">
import {ref} from 'vue';
import type {AudioTake} from './types';
defineProps<{take:AudioTake}>();
const open=ref(false);
</script>
<template>
 <div class="take-info" :class="{open}"><button type="button" class="take-info-trigger" aria-label="Informationen zu dieser Aufnahme" :aria-expanded="open" title="Informationen zur Aufnahme" @click="open=!open">i</button><div class="take-details" role="note" aria-label="Einstellungen dieser Aufnahme">
  <strong>So entstand diese Aufnahme</strong>
  <dl v-if="take.input"><dt>Anbieter / Profil</dt><dd>{{ take.input.profileName || take.input.provider }}</dd><dt>API-Adresse</dt><dd>{{ take.input.baseUrl }}</dd><dt>Modell</dt><dd>{{ take.input.model }}</dd><dt>Stimme</dt><dd>{{ take.input.voiceId }}</dd><dt>Anbieterformat → Wiedergabe</dt><dd>{{ (take.input.format || take.originalFormat || 'wav').toUpperCase() }} → WAV · {{ (take.durationMs/1000).toFixed(1) }} s</dd><dt>Regie</dt><dd>{{ take.input.direction || 'Keine' }}</dd><dt>Tempo / Nachpause</dt><dd>{{ take.input.pace }}× / {{ take.input.pauseMs }} ms</dd><dt>Umfang</dt><dd>{{ take.input.scope==='selection'?'Markierte Passage':take.blockId?'Ganzer Block':'Hörprobe' }}</dd><dt>Gesprochener Text</dt><dd class="take-source">{{ take.input.text }}</dd></dl>
  <p v-else>{{ take.provider }} · {{ take.voiceId }}</p>
 </div></div>
</template>
