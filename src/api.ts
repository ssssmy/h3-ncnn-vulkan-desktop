import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  AppSettings,
  DownloadEvent,
  GenerateRequest,
  JobEvent,
  LoraItem,
  ModelPack,
  SetupStatus
} from './types'

export function getSetupStatus(): Promise<SetupStatus> {
  return invoke('get_setup_status')
}

export function saveSettings(patch: Partial<AppSettings>): Promise<SetupStatus> {
  return invoke('save_settings', { patch })
}

export function resetPaths(): Promise<SetupStatus> {
  return invoke('reset_paths')
}

export function downloadEngine(): Promise<SetupStatus> {
  return invoke('download_engine')
}

export function downloadModels(pack: ModelPack): Promise<SetupStatus> {
  return invoke('download_models', { pack })
}

export function listLoras(): Promise<LoraItem[]> {
  return invoke('list_loras')
}

export function downloadLora(id: string): Promise<LoraItem[]> {
  return invoke('download_lora', { id })
}

export function startJob(request: GenerateRequest): Promise<void> {
  return invoke('start_job', { request })
}

export function stopJob(): Promise<boolean> {
  return invoke('stop_job')
}

export function onJobEvent(handler: (event: JobEvent) => void): Promise<UnlistenFn> {
  return listen<JobEvent>('job://event', (event) => handler(event.payload))
}

export function onDownloadEvent(handler: (event: DownloadEvent) => void): Promise<UnlistenFn> {
  return listen<DownloadEvent>('download://event', (event) => handler(event.payload))
}
