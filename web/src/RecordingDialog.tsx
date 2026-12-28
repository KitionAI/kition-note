import { useEffect, useRef, useState } from 'react'
import { Button, Dialog, type HostConnection, type KitEngine } from '@kition/base/editor'
import { Slider } from '@kition/tessera/ui'
import type { Strings } from './App'

type Info = { duration: number; width: number; height: number; channels: number; rate: number }
type Player = { play: () => Promise<void>; pause: () => void; seek: (time: number) => void }

const clock = (time: number) => `${Math.floor(time / 60)}:${String(Math.floor(time % 60)).padStart(2, '0')}`

/** The worker decodes a local attachment. Only PCM and the current RGBA picture
 * reach the player. The audio device clock drives both tracks during playback. */
export function RecordingDialog({ path, host, doc, t, close }: { path: string; host: HostConnection; doc: KitEngine; t: Strings; close: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const player = useRef<Player | null>(null)
  const [info, setInfo] = useState<Info | null>(null)
  const [time, setTime] = useState(0)
  const [playing, setPlaying] = useState(false)
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    let live = true
    let opened = false
    let timer = 0
    let device: AudioContext | undefined
    let source: AudioBufferSourceNode | undefined
    let buffer: AudioBuffer | undefined
    let running = false
    let position = 0
    let origin = 0
    let request = 0
    let drawing = false
    let pending: number | null = null
    let audio: Float32Array | undefined
    const now = () => device?.currentTime ?? performance.now() / 1000
    const stop = () => {
      window.cancelAnimationFrame(timer)
      running = false
      source?.stop()
      source = undefined
      if (live) setPlaying(false)
    }
    const error = () => {
      if (!live) return
      stop()
      setFailed(true)
    }
    const load = async () => {
      const { bytes } = await host.peer.request('host/read', { path })
      if (!live) return
      const data = new Uint8Array(bytes as ArrayBuffer)
      if (!data.length || data.length > 32 << 20) throw new Error('attachment size')
      opened = true
      const meta = JSON.parse(await doc.invoke<string>('openRecording', data)) as Info
      if (!live) return
      if (meta.channels) audio = await doc.invoke<Float32Array>('recordingSamples')
      if (!live) return
      setInfo(meta)
      const draw = async (at: number) => {
        if (!meta.width || !live) return
        // Coalesce requests while the worker is busy. A seek invalidates the
        // in-flight picture, but ordinary playback can still display it.
        if (drawing) {
          pending = at
          return
        }
        drawing = true
        const generation = request
        try {
          const rgba = await doc.invoke<Uint8Array>('recordingFrame', at)
          if (live && generation === request) {
            const picture = new ImageData(new Uint8ClampedArray(rgba), meta.width, meta.height)
            canvas.current?.getContext('2d')?.putImageData(picture, 0, 0)
          }
        } catch {
          pending = null
          error()
        } finally {
          drawing = false
          const next = pending
          pending = null
          if (next !== null) void draw(next)
        }
      }
      const tick = () => {
        if (!running || !live) return
        position = Math.min(meta.duration, now() - origin)
        setTime(position)
        void draw(position)
        if (position >= meta.duration) stop()
        else timer = window.requestAnimationFrame(tick)
      }
      const start = () => {
        if (device && buffer && position < buffer.duration) {
          source = device.createBufferSource()
          source.buffer = buffer
          source.connect(device.destination)
          source.start(0, position)
        }
        origin = now() - position
        running = true
        setPlaying(true)
        tick()
      }
      player.current = {
        async play() {
          if (running) return
          if (audio) {
            device ??= new AudioContext()
            buffer = device.createBuffer(meta.channels, audio.length / meta.channels, meta.rate)
            for (let channel = 0; channel < meta.channels; channel++) {
              const output = buffer.getChannelData(channel)
              for (let i = 0; i < output.length; i++) output[i] = audio[i * meta.channels + channel] ?? 0
            }
            audio = undefined
          }
          if (device) await device.resume()
          if (!live || running) return
          if (position >= meta.duration) position = 0
          start()
        },
        pause: stop,
        seek(at) {
          const resume = running
          stop()
          request++
          position = Math.max(0, Math.min(at, meta.duration))
          setTime(position)
          if (resume && position < meta.duration) start()
          else void draw(position)
        },
      }
      timer = window.requestAnimationFrame(() => { void draw(0) })
    }
    void load().catch(error)
    return () => {
      live = false
      stop()
      player.current = null
      if (device) void device.close().catch(() => undefined)
      if (opened) void doc.invoke('closeRecording').catch(() => undefined)
    }
  }, [doc, host, path])

  return (
    <Dialog title={path.split('/').pop() || t('recordingTitle')} testId="note-recording" onClose={close}
      actions={<Button variant="ghost" onClick={close}>{t('recordingClose')}</Button>}>
      {failed ? <p role="alert">{t('recordingFailed')}</p> : (
        <>
          <canvas ref={canvas} width={info?.width ?? 0} height={info?.height ?? 0}
            hidden={!info?.width} style={{ maxWidth: '100%', maxHeight: '50vh' }} />
          {info ? (
            <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
              <Button data-testid="note-recording-play" onClick={() => {
                if (playing) player.current?.pause()
                else void player.current?.play().catch(() => setFailed(true))
              }}>{t(playing ? 'recordingPause' : 'recordingPlay')}</Button>
              <Slider aria-label={t('recordingSeek')} min={0} max={info.duration} step={0.01} value={time} onChange={(v) => player.current?.seek(v)} />
              <span>{clock(time)} / {clock(info.duration)}</span>
            </div>
          ) : <p role="status">{t('recordingLoading')}</p>}
        </>
      )}
    </Dialog>
  )
}
