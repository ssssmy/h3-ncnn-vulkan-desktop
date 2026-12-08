import { useEffect, useMemo, useRef, useState } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { openPath, revealItemInDir } from '@tauri-apps/plugin-opener'
import {
  downloadEngine,
  downloadLora,
  downloadModels,
  getSetupStatus,
  listLoras,
  onDownloadEvent,
  onJobEvent,
  resetPaths,
  saveSettings,
  startJob,
  stopJob
} from './api'
import {
  LORA_PACKS,
  MODEL_PACKS,
  RESOLUTION_PRESETS,
  alignedFrameCount,
  clampImageShortEdge,
  clampVideoShortEdge,
  isPiH3,
  keyframeCount,
  loraPackInstalled,
  prepareGenerateRequest,
  snapDimension,
  type GenerateForm,
  type LoraItem,
  type ModelPack,
  type SetupStatus,
  type Workflow
} from './types'

type Page = 'setup' | 'generate'

const defaultRequest = (): GenerateForm => ({
  workflow: 't2va',
  prompt: 'A red ceramic teapot slowly rotates on a pale oak table in daylight.',
  width: 384,
  height: 256,
  frames: 56,
  steps: 50,
  seed: 42,
  roughMode: 0,
  outputName: 'teapot.webm',
  images: [],
  lastImage: '',
  referenceAudios: [],
  referenceVideos: [],
  referenceShortEdge: 2048,
  referenceVideoShortEdge: 768,
  extraSegments: [],
  loras: [],
  ramBudgetMiB: 0,
  vramBudgetMiB: 4096,
  kvCacheMiB: 0,
  bakeModulations: '',
  estimateOnly: false
})

export default function App() {
  const [page, setPage] = useState<Page>('setup')
  const [status, setStatus] = useState<SetupStatus | null>(null)
  const [busy, setBusy] = useState(false)
  const [running, setRunning] = useState(false)
  const [logs, setLogs] = useState<string[]>([])
  const [lastOutput, setLastOutput] = useState<string | null>(null)
  const [form, setForm] = useState(defaultRequest)
  const [error, setError] = useState<string | null>(null)
  const [loras, setLoras] = useState<LoraItem[]>([])
  const [selectedLora, setSelectedLora] = useState('')
  const [loraNote, setLoraNote] = useState('')
  const skipLoraAutoselect = useRef(false)

  const readyForGenerate = Boolean(status?.engineReady && status.modelReady.t2va)

  const refresh = async () => {
    const next = await getSetupStatus()
    setStatus(next)
    try {
      const items = await listLoras()
      setLoras(items)
    } catch {
      setLoras([])
    }
    if (next.engineReady && next.modelReady.t2va) {
      setPage((current) => (current === 'setup' ? 'generate' : current))
    }
  }

  const applyLora = (path: string, items = loras) => {
    skipLoraAutoselect.current = path === ''
    setSelectedLora(path)
    if (!path) {
      setLoraNote('')
      setForm((prev) => ({ ...prev, loras: [], steps: 50 }))
      return
    }
    const item = items.find((entry) => entry.path === path)
    setLoraNote(item?.note ?? '')
    setForm((prev) => ({
      ...prev,
      loras: [{ path, scale: 1 }],
      steps: item?.suggestedSteps ?? prev.steps
    }))
  }

  const installedPackFile = (items: LoraItem[], packId: string) => {
    const pack = LORA_PACKS.find((item) => item.id === packId)
    if (!pack) return undefined
    return items.find((item) => loraPackInstalled([item], pack.marker))
  }

  useEffect(() => {
    void refresh().catch((err: unknown) => {
      setError(err instanceof Error ? err.message : String(err))
    })
  }, [])

  useEffect(() => {
    let disposed = false
    const unlistens: Array<() => void> = []
    const pushLog = (line: string) =>
      setLogs((prev) => (prev[prev.length - 1] === line ? prev : [...prev, line]))

    void onJobEvent((event) => {
      if (event.type === 'started') {
        setRunning(true)
        setLastOutput(event.outputPath)
        pushLog(`> ${event.command}`)
      } else if (event.type === 'log') {
        if (event.line.includes('available VRAM fell below')) {
          setError('显存预算太满，文本编码器的工作区放不下。把显存预算降到 4096 或 2048 后再生成。')
        }
        pushLog(event.line)
      } else if (event.type === 'exit') {
        setRunning(false)
        pushLog(`exit code: ${event.code ?? 'null'}`)
        setLastOutput(event.outputPath)
      } else if (event.type === 'error') {
        setRunning(false)
        setError(event.message)
        pushLog(`error: ${event.message}`)
      }
    }).then((fn) => {
      if (disposed) fn()
      else unlistens.push(fn)
    })

    void onDownloadEvent((event) => {
      if (event.type === 'log') {
        pushLog(event.line)
      } else if (event.type === 'done') {
        pushLog(event.message)
      }
    }).then((fn) => {
      if (disposed) fn()
      else unlistens.push(fn)
    })

    return () => {
      disposed = true
      unlistens.forEach((fn) => fn())
    }
  }, [])

  useEffect(() => {
    if (skipLoraAutoselect.current || selectedLora) return
    const match = installedPackFile(loras, LORA_PACKS[0].id)
    if (!match) return
    applyLora(match.path, loras)
  }, [loras])

  const appendLog = (line: string) => setLogs((prev) => [...prev, line])

  const pickDirectory = async (title: string) => {
    const selected = await open({
      directory: true,
      multiple: false,
      title
    })
    return typeof selected === 'string' ? selected : null
  }

  const onDownloadEngine = async () => {
    setBusy(true)
    setError(null)
    appendLog('开始安装引擎…')
    try {
      const next = await downloadEngine()
      setStatus(next)
      appendLog('引擎安装完成')
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      setError(message)
      appendLog(message)
    } finally {
      setBusy(false)
    }
  }

  const onDownloadPack = async (pack: ModelPack) => {
    setBusy(true)
    setError(null)
    appendLog(`开始下载模型包：${pack}`)
    try {
      const next = await downloadModels(pack)
      setStatus(next)
      appendLog(`模型包完成：${pack}`)
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      setError(message)
      appendLog(message)
    } finally {
      setBusy(false)
    }
  }

  const onDownloadLora = async (id: string) => {
    const pack = LORA_PACKS.find((item) => item.id === id)
    setBusy(true)
    setError(null)
    appendLog(`开始下载 LoRA：${pack?.title ?? id}`)
    try {
      const items = await downloadLora(id)
      setLoras(items)
      appendLog(`LoRA 下载完成：${pack?.title ?? id}`)
      if (!pack) return
      const match = items.find((item) => loraPackInstalled([item], pack.marker))
      if (!match) return
      setSelectedLora(match.path)
      setLoraNote(match.note)
      setForm((prev) => ({
        ...prev,
        loras: [{ path: match.path, scale: 1 }],
        steps: match.suggestedSteps ?? prev.steps
      }))
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      setError(message)
      appendLog(message)
    } finally {
      setBusy(false)
    }
  }

  const pickFiles = async (title: string, extensions: string[]) => {
    const selected = await open({
      multiple: true,
      title,
      filters: [{ name: title, extensions }]
    })
    if (Array.isArray(selected)) return selected
    return selected ? [selected] : []
  }

  const onGenerate = async (estimateOnly = false, bakeModulations = form.bakeModulations) => {
    const prepared = prepareGenerateRequest(form, estimateOnly, bakeModulations)
    if ('error' in prepared) {
      setError(prepared.error)
      return
    }
    setError(null)
    setLogs([])
    try {
      await startJob(prepared.request)
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      setError(message)
    }
  }

  const workflowHint = useMemo(() => {
    if (form.workflow === 't2va') return '文生视频：只需要提示词。'
    if (form.workflow === 'fl2va') {
      return '首尾帧：至少一张关键帧、最后一帧或一条参考音频。三张及以上才分段。'
    }
    return '参考生成：至少一张图、一段视频或一条音频。'
  }, [form.workflow])

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <h1>H3 Studio</h1>
          <p>面向小白的 h3-ncnn-vulkan 桌面客户端。先装引擎，再下模型，然后一键生成。</p>
        </div>
        <nav className="nav">
          <button className={page === 'setup' ? 'active' : ''} onClick={() => setPage('setup')}>
            <span className="label">1. 准备环境</span>
            <span className="hint">引擎 · 模型 · 目录</span>
          </button>
          <button
            className={page === 'generate' ? 'active' : ''}
            onClick={() => setPage('generate')}
            disabled={!readyForGenerate}
          >
            <span className="label">2. 开始生成</span>
            <span className="hint">{readyForGenerate ? '文生视频 / 首尾帧' : '先完成准备工作'}</span>
          </button>
        </nav>
        <div className="sidebar-foot">
          上游项目：nihui/h3-ncnn-vulkan
          <br />
          模型授权遵循 MiniMax H3 Community License
        </div>
      </aside>

      <main className="content">
        {error ? (
          <div className="panel" style={{ marginBottom: 18 }}>
            <strong>出错了</strong>
            <p className="muted">{error}</p>
          </div>
        ) : null}

        {page === 'setup' ? (
          <>
            <div className="hero-steps">
              <div className="hero-step">
                <strong>01</strong>
                <div>选择大磁盘工作目录</div>
              </div>
              <div className="hero-step">
                <strong>02</strong>
                <div>下载 Windows 引擎</div>
              </div>
              <div className="hero-step">
                <strong>03</strong>
                <div>下载文生视频模型包</div>
              </div>
            </div>

            <section className="panel">
              <div className="panel-header">
                <div>
                  <h2>工作目录</h2>
                  <p>
                    模型大约 128–206 GB。可以新建目录下载，也可以把引擎/模型直接指到你已经下好的路径。
                  </p>
                </div>
                <span className={`status-pill ${status?.engineReady ? '' : 'warn'}`}>
                  {status?.engineReady ? '引擎已就绪' : '引擎未安装'}
                </span>
              </div>

              <div className="field">
                <label>工作目录</label>
                <div className="row">
                  <div className="path-box">{status?.settings.workDir ?? '…'}</div>
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const dir = await pickDirectory('选择 H3 Studio 工作目录')
                      if (!dir) return
                      const next = await saveSettings({ workDir: dir })
                      setStatus(next)
                    }}
                  >
                    更改
                  </button>
                </div>
                <div className="help">
                  若你已经下载好引擎/模型，不必重新下：下面三个目录可分别指向现有文件夹。
                </div>
              </div>

              <div className="field">
                <label>引擎目录（exe 所在目录）</label>
                <div className="row">
                  <div className="path-box">{status?.settings.engineDir}</div>
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const dir = await pickDirectory('选择已有引擎目录（含 h3-ncnn-vulkan.exe）')
                      if (!dir) return
                      const next = await saveSettings({ engineDir: dir })
                      setStatus(next)
                    }}
                  >
                    选择已有
                  </button>
                </div>
                <div className="help">
                  官方包没有单独的 engine 文件夹。选解压根目录即可，例如 `C:\AI\h3-ncnn-vulkan`。
                </div>
              </div>

              <div className="field">
                <label>模型目录</label>
                <div className="row">
                  <div className="path-box">{status?.settings.modelDir}</div>
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const dir = await pickDirectory('选择已有模型目录（含 h3 子目录）')
                      if (!dir) return
                      const next = await saveSettings({ modelDir: dir })
                      setStatus(next)
                    }}
                  >
                    选择已有
                  </button>
                </div>
                <div className="help">
                  选包含 `h3/` 的那一层，例如 `...\models`，而不是再往里点进 `h3`。
                </div>
              </div>

              <div className="field">
                <label>输出目录</label>
                <div className="row">
                  <div className="path-box">{status?.settings.outputDir}</div>
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const dir = await pickDirectory('选择输出目录')
                      if (!dir) return
                      const next = await saveSettings({ outputDir: dir })
                      setStatus(next)
                    }}
                  >
                    更改
                  </button>
                </div>
              </div>

              <div className="field">
                <label>LoRA / Adapter 目录</label>
                <div className="row">
                  <div className="path-box">{status?.settings.loraDir}</div>
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const dir = await pickDirectory('选择 LoRA 目录')
                      if (!dir) return
                      const next = await saveSettings({ loraDir: dir })
                      setStatus(next)
                      const items = await listLoras()
                      setLoras(items)
                    }}
                  >
                    选择已有
                  </button>
                </div>
                <div className="help">
                  下载的 LoRA 会放在这里，并保持上游文件名。也可以指向已经下好的目录。
                </div>
              </div>

              <div className="field">
                <label>权重临时目录</label>
                <div className="row">
                  <div className="path-box">{status?.settings.weightTmpDir}</div>
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const dir = await pickDirectory('选择权重临时目录')
                      if (!dir) return
                      const next = await saveSettings({ weightTmpDir: dir })
                      setStatus(next)
                    }}
                  >
                    更改
                  </button>
                </div>
                <div className="help">显存放不下时，权重会临时写到这里。请选剩余空间较大的磁盘。</div>
              </div>

              <div className="field">
                <label htmlFor="gpu-index">显卡序号</label>
                <div className="row">
                  <input
                    id="gpu-index"
                    type="number"
                    min={-1}
                    value={status?.settings.preferredGpu ?? -1}
                    onChange={(e) =>
                      setStatus((prev) =>
                        prev
                          ? {
                              ...prev,
                              settings: {
                                ...prev.settings,
                                preferredGpu: Number(e.target.value)
                              }
                            }
                          : prev
                      )
                    }
                  />
                  <button
                    className="btn"
                    disabled={busy || !status}
                    onClick={async () => {
                      if (!status) return
                      const next = await saveSettings({ preferredGpu: status.settings.preferredGpu })
                      setStatus(next)
                    }}
                  >
                    保存
                  </button>
                </div>
                <div className="help">-1 表示自动选择。0 是日志里的第一块显卡。</div>
              </div>

              <div className="field">
                <label>Hugging Face Endpoint</label>
                <div className="row">
                  <input
                    value={status?.settings.hfEndpoint ?? ''}
                    onChange={(e) =>
                      setStatus((prev) =>
                        prev
                          ? {
                              ...prev,
                              settings: { ...prev.settings, hfEndpoint: e.target.value }
                            }
                          : prev
                      )
                    }
                  />
                  <button
                    className="btn"
                    disabled={busy || !status}
                    onClick={async () => {
                      if (!status) return
                      const next = await saveSettings({ hfEndpoint: status.settings.hfEndpoint })
                      setStatus(next)
                    }}
                  >
                    保存
                  </button>
                </div>
                <div className="help">国内可改成 https://hf-mirror.com</div>
              </div>

              <div className="row" style={{ justifyContent: 'flex-start', flex: '0 0 auto' }}>
                <button className="btn btn-primary" disabled={busy} onClick={() => void onDownloadEngine()}>
                  {status?.engineReady ? '重新下载引擎' : '下载引擎'}
                </button>
                <button
                  className="btn"
                  disabled={busy}
                  onClick={async () => {
                    const next = await resetPaths()
                    setStatus(next)
                  }}
                >
                  恢复默认路径
                </button>
                <button className="btn" disabled={busy} onClick={() => void refresh()}>
                  刷新状态
                </button>
              </div>
            </section>

            <section className="panel">
              <div className="panel-header">
                <div>
                  <h2>模型包</h2>
                  <p>
                    需要本机已安装 Hugging Face CLI（`hf`）。推荐命令：
                    `pip install -U "huggingface_hub[cli]"`。
                  </p>
                </div>
              </div>
              <div className="cards">
                {MODEL_PACKS.map((pack) => {
                  const ready = Boolean(status?.modelReady[pack.id])
                  return (
                    <div className="card" key={pack.id}>
                      <div className="meta">
                        <h3>{pack.title}</h3>
                        <span className={`status-pill ${ready ? '' : 'warn'}`}>
                          {ready ? '已就绪' : pack.sizeHint}
                        </span>
                      </div>
                      <p>{pack.description}</p>
                      <div>
                        <button
                          className="btn"
                          disabled={busy}
                          onClick={() => void onDownloadPack(pack.id)}
                        >
                          {ready ? '重新下载' : '下载'}
                        </button>
                      </div>
                    </div>
                  )
                })}
              </div>
              {status?.modelMissing?.length ? (
                <div style={{ marginTop: 16 }}>
                  <div className="muted">仍缺少的关键文件：</div>
                  <ul className="checklist">
                    {status.modelMissing.slice(0, 8).map((item) => (
                      <li key={item}>{item}</li>
                    ))}
                  </ul>
                </div>
              ) : null}
            </section>

            <section className="panel">
              <div className="panel-header">
                <div>
                  <h2>LoRA / Adapter</h2>
                  <p>从发布者仓库下载到上面的 LoRA 目录。选中后，生成页会自动填建议步数。</p>
                </div>
              </div>
              <div className="cards">
                {LORA_PACKS.map((pack) => {
                  const ready = loraPackInstalled(loras, pack.marker)
                  return (
                    <div className="card" key={pack.id}>
                      <div className="meta">
                        <h3>{pack.title}</h3>
                        <span className={`status-pill ${ready ? '' : 'warn'}`}>
                          {ready ? '已下载' : pack.sizeHint}
                        </span>
                      </div>
                      <p>{pack.description}</p>
                      <div>
                        <button
                          className="btn"
                          disabled={busy}
                          onClick={() => void onDownloadLora(pack.id)}
                        >
                          {ready ? '重新下载' : '下载'}
                        </button>
                      </div>
                    </div>
                  )
                })}
              </div>
            </section>
          </>
        ) : (
          <div className="grid-2">
            <section className="panel">
              <div className="panel-header">
                <div>
                  <h2>生成</h2>
                  <p>{workflowHint}</p>
                </div>
              </div>

              <div className="field">
                <label>模式</label>
                <select
                  value={form.workflow}
                  onChange={(e) =>
                    setForm((prev) => ({ ...prev, workflow: e.target.value as Workflow }))
                  }
                >
                  <option value="t2va">文生视频（T2VA）</option>
                  <option value="fl2va" disabled={!status?.modelReady.fl2va}>
                    首尾帧（FL2VA）
                  </option>
                  <option value="ref2va" disabled={!status?.modelReady.ref2va}>
                    参考生成（Ref2VA）
                  </option>
                </select>
              </div>

              <div className="field">
                <label htmlFor="prompt">提示词</label>
                <textarea
                  id="prompt"
                  value={form.prompt}
                  onChange={(e) => setForm((prev) => ({ ...prev, prompt: e.target.value }))}
                />
                {form.workflow === 'fl2va' ? (
                  <div className="help">第一段镜头用这段提示词。后续分段在下面单独写。</div>
                ) : null}
              </div>

              <div className="field">
                <label htmlFor="resolution">分辨率</label>
                <select
                  id="resolution"
                  value={
                    RESOLUTION_PRESETS.some(
                      (preset) => preset.width === form.width && preset.height === form.height
                    )
                      ? `${form.width}x${form.height}`
                      : 'custom'
                  }
                  onChange={(e) => {
                    const preset = RESOLUTION_PRESETS.find(
                      (item) => `${item.width}x${item.height}` === e.target.value
                    )
                    if (!preset) return
                    setForm((prev) => ({ ...prev, width: preset.width, height: preset.height }))
                  }}
                >
                  {RESOLUTION_PRESETS.map((preset) => (
                    <option key={preset.id} value={`${preset.width}x${preset.height}`}>
                      {preset.label} · {preset.note}
                    </option>
                  ))}
                  <option value="custom">自定义 {form.width}×{form.height}</option>
                </select>
                <div className="budget-row">
                  <div className="field">
                    <label htmlFor="width">宽</label>
                    <input
                      id="width"
                      type="number"
                      min={32}
                      max={4096}
                      step={32}
                      value={form.width}
                      onChange={(e) =>
                        setForm((prev) => ({ ...prev, width: Number(e.target.value) || 32 }))
                      }
                      onBlur={() =>
                        setForm((prev) => ({ ...prev, width: snapDimension(prev.width) }))
                      }
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="height">高</label>
                    <input
                      id="height"
                      type="number"
                      min={32}
                      max={4096}
                      step={32}
                      value={form.height}
                      onChange={(e) =>
                        setForm((prev) => ({ ...prev, height: Number(e.target.value) || 32 }))
                      }
                      onBlur={() =>
                        setForm((prev) => ({ ...prev, height: snapDimension(prev.height) }))
                      }
                    />
                  </div>
                </div>
                <div className="help">宽和高按 32 的倍数对齐，范围 32–4096。</div>
              </div>

              <div className="field">
                <label>本次使用的 LoRA</label>
                {(form.loras ?? []).length === 0 ? (
                  <div className="help">还没有选中。点「添加 LoRA」后从已下载的文件里选。新的适配器在准备页下载。</div>
                ) : (
                  (form.loras ?? []).map((lora, index) => (
                    <div className="lora-row" key={`${lora.path}-${index}`}>
                      <select
                        aria-label={`LoRA ${index + 1}`}
                        value={lora.path}
                        onChange={(e) => {
                          const path = e.target.value
                          const item = loras.find((entry) => entry.path === path)
                          if (
                            path &&
                            isPiH3(path) &&
                            (form.loras ?? []).some(
                              (entry, entryIndex) => entryIndex !== index && isPiH3(entry.path)
                            )
                          ) {
                            setError('不能同时使用两个 pi-H3。')
                            return
                          }
                          setError(null)
                          setForm((prev) => ({
                            ...prev,
                            loras: (prev.loras ?? []).map((entry, entryIndex) =>
                              entryIndex === index
                                ? { path, scale: isPiH3(path) ? 1 : (entry.scale ?? 1) }
                                : entry
                            ),
                            steps: item?.suggestedSteps ?? prev.steps
                          }))
                          setSelectedLora(path)
                          setLoraNote(item?.note ?? '')
                        }}
                      >
                        <option value="">选择文件</option>
                        {loras.map((item) => (
                          <option key={item.id} value={item.path}>
                            {item.name}
                          </option>
                        ))}
                      </select>
                      <label className="scale-field">
                        强度
                        <input
                          aria-label={`LoRA ${index + 1} 强度`}
                          type="number"
                          min={0}
                          step={0.1}
                          value={isPiH3(lora.path) ? 1 : (lora.scale ?? 1)}
                          disabled={isPiH3(lora.path)}
                          onChange={(e) =>
                            setForm((prev) => ({
                              ...prev,
                              loras: (prev.loras ?? []).map((entry, entryIndex) =>
                                entryIndex === index
                                  ? { ...entry, scale: Number(e.target.value) }
                                  : entry
                              )
                            }))
                          }
                        />
                      </label>
                      <button
                        className="btn"
                        type="button"
                        onClick={() =>
                          setForm((prev) => ({
                            ...prev,
                            loras: (prev.loras ?? []).filter((_, entryIndex) => entryIndex !== index)
                          }))
                        }
                      >
                        移除
                      </button>
                    </div>
                  ))
                )}
                <div>
                  <button
                    className="btn"
                    type="button"
                    onClick={() =>
                      setForm((prev) => ({
                        ...prev,
                        loras: [...(prev.loras ?? []), { path: '', scale: 1 }]
                      }))
                    }
                  >
                    添加 LoRA
                  </button>
                </div>
                <div className="help">
                  {form.workflow === 'ref2va' && (form.loras ?? []).some((lora) => isPiH3(lora.path))
                    ? 'pi-H3 不能用于参考生成。'
                    : loraNote ||
                      '可以叠多个。强度 1 是默认。pi-H3 强度固定为 1，也不能叠两个。'}
                </div>
              </div>

              <div className="field">
                <div className="grid-3">
                  <div className="field">
                    <label htmlFor="frames">帧数</label>
                    <input
                      id="frames"
                      type="number"
                      min={6}
                      max={345}
                      value={form.frames}
                      onChange={(e) =>
                        setForm((prev) => ({ ...prev, frames: Number(e.target.value) || 56 }))
                      }
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="steps">步数</label>
                    <input
                      id="steps"
                      type="number"
                      min={2}
                      max={1000}
                      value={form.steps}
                      onChange={(e) =>
                        setForm((prev) => ({ ...prev, steps: Number(e.target.value) || 50 }))
                      }
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="seed">种子</label>
                    <input
                      id="seed"
                      type="number"
                      value={form.seed}
                      onChange={(e) =>
                        setForm((prev) => ({ ...prev, seed: Number(e.target.value) || 42 }))
                      }
                    />
                  </div>
                </div>
                <div className="help">
                  {alignedFrameCount(form.frames) == null
                    ? '帧数要大于 5，并且不超过 345。'
                    : `帧数 ${form.frames} 会按 17×n+5 对齐成 ${alignedFrameCount(form.frames)}。少于 22 会抬到 22。`}
                  步数对应 <code>-l</code>，范围 2–1000。选中带预设的 LoRA 时会填入引擎步数。
                </div>
              </div>

              {form.workflow === 'fl2va' ? (
                <div className="field">
                  <label>后续分段</label>
                  {Array.from(
                    { length: Math.max(0, keyframeCount(form.images, form.lastImage) - 2) },
                    (_, index) => form.extraSegments[index] ?? { prompt: '', frames: form.frames }
                  ).map((segment, index) => (
                    <div className="lora-row" key={`segment-${index}`}>
                      <input
                        aria-label={`第 ${index + 2} 段提示词`}
                        value={segment.prompt}
                        placeholder="留空则共用上面的提示词"
                        onChange={(e) =>
                          setForm((prev) => {
                            const count = Math.max(0, keyframeCount(prev.images, prev.lastImage) - 2)
                            const next = Array.from({ length: count }, (_, row) => ({
                              prompt: prev.extraSegments[row]?.prompt ?? '',
                              frames: prev.extraSegments[row]?.frames ?? prev.frames
                            }))
                            next[index] = { ...next[index], prompt: e.target.value }
                            return { ...prev, extraSegments: next }
                          })
                        }
                      />
                      <label className="scale-field">
                        帧数
                        <input
                          aria-label={`第 ${index + 2} 段帧数`}
                          type="number"
                          min={6}
                          max={345}
                          value={segment.frames}
                          onChange={(e) =>
                            setForm((prev) => {
                              const count = Math.max(0, keyframeCount(prev.images, prev.lastImage) - 2)
                              const next = Array.from({ length: count }, (_, row) => ({
                                prompt: prev.extraSegments[row]?.prompt ?? '',
                                frames: prev.extraSegments[row]?.frames ?? prev.frames
                              }))
                              next[index] = {
                                ...next[index],
                                frames: Number(e.target.value) || prev.frames
                              }
                              return { ...prev, extraSegments: next }
                            })
                          }
                        />
                      </label>
                    </div>
                  ))}
                  <div className="help">
                    两张及以下只用上面的提示词和帧数。三张及以上按相邻关键帧分段，最后一帧也算一张。
                  </div>
                </div>
              ) : null}

              {(form.workflow === 'fl2va' || form.workflow === 'ref2va') && (
                <div className="field">
                  <label>关键帧 / 参考图</label>
                  <div className="row">
                    <div className="path-box">
                      {form.images.length ? form.images.join('\n') : '未选择'}
                    </div>
                    <button
                      className="btn"
                      type="button"
                      onClick={async () => {
                        const files = await pickFiles('选择图片', ['png', 'jpg', 'jpeg', 'webp'])
                        setForm((prev) => ({ ...prev, images: files.slice(0, 9) }))
                      }}
                    >
                      选择
                    </button>
                  </div>
                  <div className="help">按提示词里的顺序排列。参考生成最多 9 张。</div>
                </div>
              )}

              {form.workflow === 'fl2va' ? (
                <div className="field">
                  <label>最后一帧</label>
                  <div className="row">
                    <div className="path-box">{form.lastImage || '未选择'}</div>
                    <button
                      className="btn"
                      type="button"
                      onClick={async () => {
                        const files = await pickFiles('选择最后一帧', ['png', 'jpg', 'jpeg', 'webp'])
                        setForm((prev) => ({ ...prev, lastImage: files[0] ?? '' }))
                      }}
                    >
                      选择
                    </button>
                    <button
                      className="btn"
                      type="button"
                      onClick={() => setForm((prev) => ({ ...prev, lastImage: '' }))}
                    >
                      清除
                    </button>
                  </div>
                  <div className="help">单独指定结尾画面。不选则只使用上面的关键帧顺序。</div>
                </div>
              ) : null}

              {form.workflow === 'fl2va' || form.workflow === 'ref2va' ? (
                <div className="field">
                  <label>参考音频</label>
                  <div className="row">
                    <div className="path-box">
                      {form.referenceAudios.length ? form.referenceAudios.join('\n') : '未选择'}
                    </div>
                    <button
                      className="btn"
                      type="button"
                      onClick={async () => {
                        const files = await pickFiles('选择参考音频', ['wav', 'webm', 'mkv'])
                        setForm((prev) => ({
                          ...prev,
                          referenceAudios: files.slice(0, form.workflow === 'fl2va' ? 1 : 3)
                        }))
                      }}
                    >
                      选择
                    </button>
                  </div>
                  <div className="help">
                    提示词里写成 &lt;Audio 1&gt;。首尾帧可用 1 条，参考生成最多 3 条。
                  </div>
                </div>
              ) : null}

              {form.workflow === 'ref2va' ? (
                <>
                  <div className="field">
                    <label>参考视频</label>
                    <div className="row">
                      <div className="path-box">
                        {form.referenceVideos.length ? form.referenceVideos.join('\n') : '未选择'}
                      </div>
                      <button
                        className="btn"
                        type="button"
                        onClick={async () => {
                          const files = await pickFiles('选择参考视频', ['webm', 'mkv'])
                          setForm((prev) => ({ ...prev, referenceVideos: files.slice(0, 3) }))
                        }}
                      >
                        选择
                      </button>
                    </div>
                    <div className="help">WebM 或 MKV，最多 3 段。提示词里写成 &lt;Video 1&gt;。</div>
                  </div>
                  <div className="field">
                    <div className="budget-row">
                      <div className="field">
                        <label htmlFor="image-edge">参考图短边</label>
                        <input
                          id="image-edge"
                          type="number"
                          min={32}
                          step={32}
                          value={form.referenceShortEdge}
                          onChange={(e) =>
                            setForm((prev) => ({
                              ...prev,
                              referenceShortEdge: Number(e.target.value) || 2048
                            }))
                          }
                          onBlur={() =>
                            setForm((prev) => ({
                              ...prev,
                              referenceShortEdge: clampImageShortEdge(prev.referenceShortEdge)
                            }))
                          }
                        />
                      </div>
                      <div className="field">
                        <label htmlFor="video-edge">参考视频短边</label>
                        <input
                          id="video-edge"
                          type="number"
                          min={32}
                          max={768}
                          step={32}
                          value={form.referenceVideoShortEdge}
                          onChange={(e) =>
                            setForm((prev) => ({
                              ...prev,
                              referenceVideoShortEdge: Number(e.target.value) || 768
                            }))
                          }
                          onBlur={() =>
                            setForm((prev) => ({
                              ...prev,
                              referenceVideoShortEdge: clampVideoShortEdge(
                                prev.referenceVideoShortEdge
                              )
                            }))
                          }
                        />
                      </div>
                    </div>
                    <div className="help">短边越小越省显存。图是 32–4096，视频最大 768。</div>
                  </div>
                </>
              ) : null}

              <div className="field">
                <label>输出文件名</label>
                <input
                  value={form.outputName}
                  onChange={(e) => setForm((prev) => ({ ...prev, outputName: e.target.value }))}
                />
                <div className="help">支持 .webm（有损）或 .mkv（无损）。</div>
              </div>

              <div className="field">
                <div className="budget-row">
                  <div className="field">
                    <label htmlFor="vram-budget">显存预算 MiB</label>
                    <input
                      id="vram-budget"
                      type="number"
                      min={0}
                      value={form.vramBudgetMiB}
                      onChange={(e) =>
                        setForm((prev) => ({
                          ...prev,
                          vramBudgetMiB: Number(e.target.value) || 0
                        }))
                      }
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="ram-budget">内存预算 MiB</label>
                    <input
                      id="ram-budget"
                      type="number"
                      min={0}
                      value={form.ramBudgetMiB}
                      onChange={(e) =>
                        setForm((prev) => ({
                          ...prev,
                          ramBudgetMiB: Number(e.target.value) || 0
                        }))
                      }
                    />
                  </div>
                </div>
                <div className="help">
                  4060 上自动预算会顶到大约 7184 MiB，文本编码器工作区就放不下。显存预算 4096
                  会把权重转到内存和磁盘；还失败就改成 2048。内存预算填 0 表示自动。
                </div>
              </div>

              <details className="disclosure">
                <summary>高级选项</summary>
                <div className="field">
                  <label htmlFor="rough-mode">粗糙模式</label>
                  <select
                    id="rough-mode"
                    value={form.roughMode}
                    onChange={(e) =>
                      setForm((prev) => ({ ...prev, roughMode: Number(e.target.value) }))
                    }
                  >
                    <option value={0}>0 精确，每步重算</option>
                    <option value={1}>1 复用文字</option>
                    <option value={2}>2 复用文字和参考</option>
                    <option value={3}>3 只在第一步计算</option>
                  </select>
                  <div className="help">数字越大越快，动作和声音越可能偏离。</div>
                </div>
                <div className="field">
                  <label htmlFor="kv-cache">K/V 缓存 MiB</label>
                  <input
                    id="kv-cache"
                    type="number"
                    min={0}
                    value={form.kvCacheMiB}
                    onChange={(e) =>
                      setForm((prev) => ({ ...prev, kvCacheMiB: Number(e.target.value) || 0 }))
                    }
                  />
                  <div className="help">0 使用引擎默认 6144。只在粗糙模式不为 0 时有意义。</div>
                </div>
                <div className="field">
                  <label htmlFor="bake">预计算调制表</label>
                  <div className="row">
                    <select
                      id="bake"
                      value={form.bakeModulations}
                      onChange={(e) =>
                        setForm((prev) => ({ ...prev, bakeModulations: e.target.value }))
                      }
                    >
                      <option value="">不预计算</option>
                      <option value="none">none 纯文字</option>
                      <option value="video">video 有画面参考</option>
                      <option value="audio">audio 有音频参考</option>
                      <option value="both">both 画面和音频</option>
                    </select>
                    <button
                      className="btn"
                      type="button"
                      disabled={running || !form.bakeModulations}
                      onClick={() => void onGenerate(false, form.bakeModulations)}
                    >
                      只预计算
                    </button>
                  </div>
                  <div className="help">
                    不输出视频，也不带图片、音频和最后一帧。粗糙模式按 0 计算。
                  </div>
                </div>
              </details>

              <div className="row actions">
                <button
                  className="btn btn-primary"
                  disabled={running || !form.prompt.trim()}
                  onClick={() => void onGenerate(false, '')}
                >
                  开始生成
                </button>
                <button className="btn" disabled={running} onClick={() => void onGenerate(true, '')}>
                  只估算显存
                </button>
                <button
                  className="btn btn-danger"
                  disabled={!running}
                  onClick={() => void stopJob()}
                >
                  停止
                </button>
              </div>
            </section>

            <section className="panel">
              <div className="panel-header">
                <div>
                  <h2>运行日志</h2>
                  <p>生成耗时取决于分辨率、帧数和显卡。请耐心等待。</p>
                </div>
                <span className={`status-pill ${running ? 'warn' : ''}`}>
                  {running ? '运行中' : '空闲'}
                </span>
              </div>
              <pre className="log">{logs.length ? logs.join('\n') : '等待任务…'}</pre>
              {lastOutput ? (
                <div style={{ marginTop: 14 }} className="row">
                  <div className="path-box">{lastOutput}</div>
                  <button className="btn" onClick={() => void openPath(lastOutput)}>
                    打开
                  </button>
                  <button className="btn" onClick={() => void revealItemInDir(lastOutput)}>
                    定位
                  </button>
                </div>
              ) : null}
            </section>
          </div>
        )}

        {page === 'setup' ? (
          <section className="panel" style={{ marginTop: 18 }}>
            <div className="panel-header">
              <div>
                <h2>安装日志</h2>
                <p>下载引擎和模型时的输出会显示在这里。</p>
              </div>
            </div>
            <pre className="log">{logs.length ? logs.join('\n') : '尚无日志'}</pre>
          </section>
        ) : null}
      </main>
    </div>
  )
}
