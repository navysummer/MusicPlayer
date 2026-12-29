<script setup>
import { ref, watch } from "vue";

const props = defineProps({
  open: Boolean,
  info: { type: Object, default: null },
  loading: Boolean,
  error: { type: String, default: "" },
});
const emit = defineEmits(["close"]);

const qualityIndex = ref(0);
const videoEl = ref(null);

watch(
  () => props.info,
  (v) => {
    qualityIndex.value = 0;
    if (v && videoEl.value) {
      videoEl.value.load();
    }
  }
);

watch(
  () => props.open,
  (v) => {
    if (!v && videoEl.value) {
      videoEl.value.pause();
    }
  }
);

function qualityLabel(q) {
  const map = {
    1080: "1080P 超清",
    720: "720P 高清",
    480: "480P 标清",
    240: "240P 流畅",
    "1080P": "1080P 超清",
    "720P": "720P 高清",
    "480P": "480P 标清",
    "360P": "360P 流畅",
  };
  return map[q] || `${q}`;
}

function onVideoError() {
  if (videoEl.value) videoEl.value.load();
}
</script>

<template>
  <div v-if="open" class="modal mv-modal" @click.self="emit('close')">
    <div class="mv-card">
      <div class="mv-head">
        <div class="mv-title-wrap">
          <h3>观画 · MV</h3>
          <p v-if="info" class="mv-meta">
            {{ info.title }}<span v-if="info.artist"> · {{ info.artist }}</span>
          </p>
        </div>
        <button class="icon-btn" title="关闭" @click="emit('close')">
          <svg viewBox="0 0 24 24" width="14" height="14">
            <path fill="currentColor" d="M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12 19 17.6 17.6 19 12 13.4 6.4 19 5 17.6 10.6 12 5 6.4 6.4 5Z"/>
          </svg>
        </button>
      </div>

      <div class="mv-stage">
        <div v-if="loading" class="search-state">
          <div class="spinner"></div>
          <p>正在寻觅画影…</p>
        </div>
        <div v-else-if="error" class="search-state">
          <p>{{ error }}</p>
        </div>
        <template v-else-if="info && info.streams && info.streams.length">
          <video
            ref="videoEl"
            class="mv-video"
            :src="info.streams[qualityIndex]?.url"
            :poster="info.cover || undefined"
            controls
            autoplay
            playsinline
            @error="onVideoError"
          ></video>
        </template>
        <div v-else class="search-state">
          <p>暂无可播放的 MV</p>
        </div>
      </div>

      <div v-if="info && info.streams && info.streams.length > 1" class="mv-qualities">
        <span class="mv-q-label">清晰度</span>
        <button
          v-for="(s, i) in info.streams"
          :key="i"
          class="source-chip"
          :class="{ active: i === qualityIndex }"
          @click="qualityIndex = i"
        >
          {{ qualityLabel(s.quality) }}
        </button>
      </div>
      <div v-if="info && info.cover" class="mv-foot">
        <span class="mv-tip">{{ info.artist ? `演唱：${info.artist}` : "" }}</span>
        <span v-if="info.duration" class="mv-tip">时长：{{ Math.floor(info.duration / 60) }}:{{ String(info.duration % 60).padStart(2, "0") }}</span>
      </div>
    </div>
  </div>
</template>
