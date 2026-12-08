export type Workflow = 't2va' | 'fl2va' | 'ref2va'
export type ModelPack = 't2va' | 'fl2va' | 'ref2va' | 'full'

export type AppSettings = {
  workDir: string
  engineDir: string
  modelDir: string
  outputDir: string
  weightTmpDir: string
  loraDir: string
  hfEndpoint: string
  preferredGpu: number
}

export type LoraItem = {
  id: string
  name: string
  path: string
  suggestedSteps: number | null
  note: string
}

export type LoraSpec = {
  path: string
  scale?: number
}

export type LoraPack = {
  id: string
  title: string
  sizeHint: string
  description: string
  marker: string
}

export const LORA_PACKS: LoraPack[] = [
  {
    id: 'pi-h3-4step',
    title: 'pi-H3 4-step',
    sizeHint: '约 480 MB',
    description: '文生视频或首尾帧。下载后建议步数 5，并补上模型目录里的 pi-h3.safetensors。',
    marker: 'pi_h3_4step_adapter/diffusion_pytorch_model.safetensors'
  },
  {
    id: 'pi-h3-2step',
    title: 'pi-H3 2-step',
    sizeHint: '约 480 MB',
    description: '更快的 pi-H3。下载后建议步数 3，同样会补上 pi-h3.safetensors。',
    marker: 'pi_h3_2step_adapter/diffusion_pytorch_model.safetensors'
  },
  {
    id: 'orbit',
    title: '360 Orbit',
    sizeHint: '约 148 MB',
    description: '首尾帧环绕。两张关键帧用同一张图，建议步数 29。',
    marker: 'minimax_h3_flf2v_lora_v1.safetensors'
  },
  {
    id: 'larry-turbo-v4',
    title: 'Larry Turbo V4',
    sizeHint: '约 744 MB',
    description: '文生视频 / 首尾帧加速。下载后建议步数 7。',
    marker: 'minimax_h3_turbo_v4_step600.safetensors'
  },
  {
    id: 'larry-turbo-4step',
    title: 'Larry Turbo 4-step',
    sizeHint: '约 744 MB',
    description: '更早的 4-step 权重。下载后建议步数 5。',
    marker: 'minimax_h3_turbo_4step.safetensors'
  },
  {
    id: 'pika-flex-4step-fl2va',
    title: 'Pika Flex 4-step 首尾帧',
    sizeHint: '约 3.6 GB',
    description: '官方 FL2VA 文件名，便于引擎识别预设。建议步数 5。',
    marker: 'pika_h3_flex_turbo_4step_fl2va.safetensors'
  },
  {
    id: 'character-swap-v1-5',
    title: 'Character Swap V1.5',
    sizeHint: '约 148 MB',
    description: '参考生成换角色。保持默认 50 步，源视频用参考视频，新角色用关键帧。',
    marker: 'h3_character_swap_v1.5.safetensors'
  },
  {
    id: 'fight-flow-v2',
    title: 'Fight Flow V2',
    sizeHint: '约 148 MB',
    description: '参考生成的打斗互动。保持默认 50 步。',
    marker: 'H3_Fight_Flow_V2.safetensors'
  }
]

export function loraPackInstalled(items: LoraItem[], marker: string): boolean {
  const needle = marker.replaceAll('\\', '/').toLowerCase()
  return items.some((item) => item.path.replaceAll('\\', '/').toLowerCase().endsWith(needle))
}

export type SetupStatus = {
  settings: AppSettings
  engineReady: boolean
  enginePath: string | null
  engineVersionHint: string
  modelReady: Record<string, boolean>
  modelMissing: string[]
  diskFreeGiB: number | null
  hfCli: string
}

export type Segment = {
  prompt: string
  frames: number
}

export type GenerateRequest = {
  workflow: Workflow
  prompt: string
  prompts?: string[]
  width: number
  height: number
  frames: number
  segmentFrames?: number[]
  steps: number
  seed: number
  roughMode: number
  outputName: string
  images: string[]
  lastImage: string
  referenceAudios: string[]
  referenceVideos: string[]
  referenceShortEdge: number
  referenceVideoShortEdge: number
  loras?: LoraSpec[]
  ramBudgetMiB: number
  vramBudgetMiB: number
  kvCacheMiB: number
  bakeModulations: string
  estimateOnly: boolean
}

export type GenerateForm = GenerateRequest & {
  extraSegments: Segment[]
}

export function snapDimension(value: number): number {
  const rounded = Math.round((value || 32) / 32) * 32
  return Math.min(4096, Math.max(32, rounded))
}

/** Same constants as `h3_config.h`: 17-frame VAE clips and a 5-frame tail. */
export const VAE_CLIP_FRAMES = 17
export const VAE_TAIL_FRAMES = 5
export const MAX_CLIP_FRAMES = 345

export function alignedFrameCount(requested: number): number | null {
  if (!Number.isFinite(requested) || requested <= VAE_TAIL_FRAMES || requested > MAX_CLIP_FRAMES) {
    return null
  }
  const align = VAE_TAIL_FRAMES + VAE_CLIP_FRAMES - (requested % VAE_CLIP_FRAMES)
  return requested + (align % VAE_CLIP_FRAMES)
}

export function clampImageShortEdge(value: number): number {
  const snapped = Math.round((value || 2048) / 32) * 32
  return Math.min(4096, Math.max(32, snapped))
}

export function clampVideoShortEdge(value: number): number {
  const snapped = Math.round(value || 768)
  return Math.min(768, Math.max(32, snapped))
}

export function isPiH3(path: string): boolean {
  const lower = path.replaceAll('\\', '/').toLowerCase()
  return lower.includes('pi_h3') || lower.includes('pi-h3')
}

export function keyframeCount(images: string[], lastImage: string): number {
  return images.filter((path) => path.trim()).length + (lastImage.trim() ? 1 : 0)
}

function filled(paths: string[]): string[] {
  return paths.map((path) => path.trim()).filter(Boolean)
}

export function prepareGenerateRequest(
  form: GenerateForm,
  estimateOnly: boolean,
  bakeModulations: string
): { request: GenerateRequest } | { error: string } {
  const bake = estimateOnly ? '' : bakeModulations
  const baking = bake === 'none' || bake === 'video' || bake === 'audio' || bake === 'both'
  if (bake && !baking) return { error: '调制表类型无效。' }
  if (form.steps < 2 || form.steps > 1000) return { error: '步数要在 2 到 1000 之间。' }
  if (form.roughMode < 0 || form.roughMode > 3) return { error: '粗糙模式只能是 0 到 3。' }

  const images =
    form.workflow === 't2va' || baking
      ? []
      : filled(form.images).slice(0, 9)
  const lastImage = form.workflow === 'fl2va' && !baking ? form.lastImage.trim() : ''
  const referenceAudios =
    form.workflow === 't2va' || baking
      ? []
      : filled(form.referenceAudios).slice(0, form.workflow === 'fl2va' ? 1 : 3)
  const referenceVideos =
    form.workflow === 'ref2va' && !baking ? filled(form.referenceVideos).slice(0, 3) : []
  const keyframes = images.length + (lastImage ? 1 : 0)
  const segmentCount = form.workflow === 'fl2va' && keyframes > 2 ? keyframes - 1 : 1
  const frameSource = [form.frames, ...form.extraSegments.map((segment) => segment.frames)]
  const segmentFrames = Array.from(
    { length: segmentCount },
    (_, index) => frameSource[index] ?? form.frames
  )
  if (segmentFrames.some((frames) => alignedFrameCount(frames) == null)) {
    return { error: '每段帧数要大于 5，并且不超过 345。' }
  }

  const prompt = form.prompt.trim()
  let prompts: string[] | undefined
  if (!baking && form.workflow === 'fl2va' && segmentCount > 1) {
    const extras = form.extraSegments.map((segment) => segment.prompt.trim())
    if (extras.slice(0, segmentCount - 1).some(Boolean)) {
      prompts = [prompt, ...extras].slice(0, segmentCount)
      if (prompts.length !== segmentCount || prompts.some((item) => !item)) {
        return { error: '多段首尾帧要么共用上面的提示词，要么每一段都写提示词。' }
      }
    }
  }
  if (!baking && !prompt) return { error: '请先填写提示词。' }
  if (!baking && form.workflow === 'fl2va' && keyframes === 0 && referenceAudios.length === 0) {
    return { error: '首尾帧至少要一张关键帧、最后一帧，或一条参考音频。' }
  }
  if (
    !baking &&
    form.workflow === 'ref2va' &&
    images.length + referenceVideos.length + referenceAudios.length === 0
  ) {
    return { error: '参考生成至少要一张图、一段视频或一条音频。' }
  }

  const loras = (form.loras ?? [])
    .filter((lora) => lora.path.trim())
    .map((lora) => ({
      path: lora.path.trim(),
      scale: isPiH3(lora.path) ? 1 : (lora.scale ?? 1)
    }))
  const piCount = loras.filter((lora) => isPiH3(lora.path)).length
  if (piCount > 1) return { error: '不能同时使用两个 pi-H3。' }
  if (piCount > 0 && form.workflow === 'ref2va') {
    return { error: 'pi-H3 只能用于文生视频或首尾帧。' }
  }

  const { extraSegments: _unused, ...request } = form
  void _unused
  return {
    request: {
      ...request,
      width: snapDimension(form.width),
      height: snapDimension(form.height),
      prompt: prompts?.[0] ?? prompt,
      prompts,
      frames: segmentFrames[0] ?? form.frames,
      segmentFrames: segmentCount > 1 ? segmentFrames : [],
      images,
      lastImage,
      referenceAudios,
      referenceVideos,
      referenceShortEdge:
        form.workflow === 'ref2va' && !baking ? clampImageShortEdge(form.referenceShortEdge) : 0,
      referenceVideoShortEdge:
        form.workflow === 'ref2va' && !baking
          ? clampVideoShortEdge(form.referenceVideoShortEdge)
          : 0,
      loras,
      roughMode: baking ? 0 : form.roughMode,
      estimateOnly,
      bakeModulations: bake
    }
  }
}

export type JobEvent =
  | { type: 'started'; command: string; cwd: string; outputPath: string }
  | { type: 'log'; line: string }
  | { type: 'exit'; code: number | null; outputPath: string }
  | { type: 'error'; message: string }

export type DownloadEvent =
  | { type: 'started'; label?: string }
  | { type: 'log'; line: string }
  | { type: 'done'; ok: boolean; message: string }

export const RESOLUTION_PRESETS = [
  { id: 'preview', label: '预览 384×256', width: 384, height: 256, note: '最快试跑' },
  { id: 'sd', label: '标清 640×352', width: 640, height: 352, note: '省显存' },
  { id: 'hd', label: '高清 832×480', width: 832, height: 480, note: '常用画质' },
  { id: 'fhd-wide', label: '宽屏 1280×736', width: 1280, height: 736, note: '更吃显存' }
] as const

export const MODEL_PACKS: Array<{
  id: ModelPack
  title: string
  sizeHint: string
  description: string
}> = [
  {
    id: 't2va',
    title: '文生视频（推荐起步）',
    sizeHint: '约 128 GB',
    description: '只输入文字，生成带立体声的短视频。'
  },
  {
    id: 'fl2va',
    title: '首尾帧续写',
    sizeHint: '+约 2.9 GB',
    description: '在文生视频基础上，用首帧/尾帧控制画面。'
  },
  {
    id: 'ref2va',
    title: '参考图/音/视频',
    sizeHint: '+约 70 GB',
    description: '用参考图、参考音频或参考视频约束生成。'
  },
  {
    id: 'full',
    title: '完整模型包',
    sizeHint: '约 206 GB',
    description: '一次下全量，省事但最占磁盘。'
  }
]
