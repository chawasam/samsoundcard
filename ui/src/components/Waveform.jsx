import { useEffect, useRef, useState } from 'react'
import { call } from '../lib/api'
import { t } from '../lib/i18n'

function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value))
}

function accent(shade, fallback) {
  const v = getComputedStyle(document.documentElement).getPropertyValue('--accent-' + shade).trim()
  return v ? 'rgb(' + v + ')' : fallback
}

function fmt(sec) {
  return sec.toFixed(2) + 's'
}

const CLIP = 0.99

// Display-only zoom so a quiet file fills the box instead of reading as a flat (broken) line.
// Clipping colour still uses the real level. Capped so near-silence stays near the centre.
function fitScale(peaks) {
  let max = 0
  for (const p of peaks) max = Math.max(max, Math.abs(p[0]), Math.abs(p[1]))
  return max > 0 ? Math.min(8, 0.9 / max) : 1
}

export default function Waveform({ bank, keyId, slot, playPos, playLen, title, actions }) {
  const wrapRef = useRef(null)
  const canvasRef = useRef(null)
  const overRef = useRef(null)
  const cacheRef = useRef(new Map())
  const dragRef = useRef(null)
  const [peaks, setPeaks] = useState(null)
  const [size, setSize] = useState({ w: 0, h: 0 })
  const [zoom, setZoom] = useState(1)
  const [view, setView] = useState(0)
  const [startText, setStartText] = useState(null)
  const [endText, setEndText] = useState(null)

  const duration = Math.max(0.1, (slot && slot.duration) || playLen || 1)

  useEffect(() => {
    const el = wrapRef.current
    if (!el) return undefined
    const measure = () => setSize({ w: el.clientWidth, h: el.clientHeight })
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  useEffect(() => {
    setZoom(1)
    setView(0)
    setStartText(null)
    setEndText(null)
  }, [bank, keyId])

  useEffect(() => {
    if (!slot) {
      setPeaks(null)
      return undefined
    }
    // A just-dropped file is still decoding (duration null) and get_peaks would answer all
    // zeros. Wait: the state event that sets duration re-runs this effect.
    if (slot.duration == null) {
      setPeaks([])
      return undefined
    }
    const cacheKey = bank + ':' + keyId + ':' + slot.file + ':' + slot.duration
    const cached = cacheRef.current.get(cacheKey)
    if (cached) {
      setPeaks(cached)
      return undefined
    }
    let cancelled = false
    let retry = null
    let tries = 0
    const load = () =>
      call('get_peaks', { bank, key: keyId })
        .then((result) => {
          if (cancelled) return
          // Empty = not decoded yet (keymap just opened, output device changed): ask again
          // until it is, slowing to once a second; never cache it.
          if (Array.isArray(result) && result.length > 0) {
            cacheRef.current.set(cacheKey, result)
            setPeaks(result)
            return
          }
          setPeaks([])
          retry = setTimeout(load, Math.min(1000, 250 * 2 ** tries++))
        })
        .catch(() => setPeaks([]))
    load()
    return () => {
      cancelled = true
      if (retry) clearTimeout(retry)
    }
  }, [bank, keyId, slot && slot.file, slot && slot.duration])

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || size.w === 0) return
    const dpr = window.devicePixelRatio || 1
    canvas.width = Math.round(size.w * dpr)
    canvas.height = Math.round(size.h * dpr)
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    const w = size.w
    const h = size.h
    ctx.clearRect(0, 0, w, h)

    const span = duration / zoom
    const startSec = clamp(view, 0, 1 - 1 / zoom) * duration
    const start = slot ? slot.start || 0 : 0
    const end = slot && slot.end != null ? slot.end : duration
    const startX = ((start - startSec) / span) * w
    const endX = ((end - startSec) / span) * w

    if (peaks && peaks.length > 0) {
      const wave = accent(400, '#a78bfa')
      // Draw at the key's volume, so boosting visibly grows the wave and shows where it clips.
      const gain = slot && slot.volume != null ? slot.volume : 1
      const fit = fitScale(peaks)
      for (let px = 0; px < w; px++) {
        const sec = startSec + (px / w) * span
        if (sec < 0 || sec > duration) continue
        const bucket = clamp(Math.floor((sec / duration) * peaks.length), 0, peaks.length - 1)
        const pair = peaks[bucket]
        const hi = pair[1] * gain
        const lo = pair[0] * gain
        const y0 = h / 2 - clamp(hi * fit, -1, 1) * (h / 2 - 6)
        const y1 = h / 2 - clamp(lo * fit, -1, 1) * (h / 2 - 6)
        // Red = clipping (peak at full scale after the key's volume), as in the web trim editor.
        ctx.fillStyle = hi >= CLIP || lo <= -CLIP ? '#ef4444' : wave
        ctx.fillRect(px, y0, 1, Math.max(1, y1 - y0))
      }
    }

    ctx.fillStyle = 'rgba(148,163,184,0.35)'
    ctx.fillRect(0, Math.round(h / 2), w, 1)

    ctx.fillStyle = 'rgba(9,9,11,0.45)'
    if (startX > 0) ctx.fillRect(0, 0, Math.min(startX, w), h)
    if (endX < w) ctx.fillRect(Math.max(0, endX), 0, w - Math.max(0, endX), h)

    if (startX > -12 && startX < w + 12) {
      ctx.fillStyle = '#ede9fe'
      ctx.fillRect(startX - 1, 0, 2, h)
      ctx.fillStyle = accent(500, '#8b5cf6')
      ctx.fillRect(startX - 4, 0, 8, 12)
    }
    if (endX > -12 && endX < w + 12) {
      ctx.fillStyle = '#ede9fe'
      ctx.fillRect(endX - 1, 0, 2, h)
      ctx.fillStyle = accent(500, '#8b5cf6')
      ctx.fillRect(endX - 4, 0, 8, 12)
    }

    if (playPos != null) {
      const playX = ((playPos - startSec) / span) * w
      if (playX >= 0 && playX <= w) {
        ctx.fillStyle = '#34d399'
        ctx.fillRect(playX - 1, 0, 2, h)
      }
    }
  }, [peaks, size, zoom, view, duration, slot, playPos])

  // Overview strip: the whole file, with the visible window as a draggable box.
  useEffect(() => {
    const canvas = overRef.current
    if (!canvas || size.w === 0) return
    const dpr = window.devicePixelRatio || 1
    const w = size.w
    const h = 28
    canvas.width = Math.round(w * dpr)
    canvas.height = Math.round(h * dpr)
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, w, h)
    if (peaks && peaks.length > 0) {
      ctx.fillStyle = 'rgba(161,161,170,0.6)'
      const fit = fitScale(peaks)
      for (let px = 0; px < w; px++) {
        const pair = peaks[clamp(Math.floor((px / w) * peaks.length), 0, peaks.length - 1)]
        const y0 = h / 2 - clamp(pair[1] * fit, -1, 1) * (h / 2 - 2)
        const y1 = h / 2 - clamp(pair[0] * fit, -1, 1) * (h / 2 - 2)
        ctx.fillRect(px, y0, 1, Math.max(1, y1 - y0))
      }
    }
    const start = slot ? slot.start || 0 : 0
    const end = slot && slot.end != null ? slot.end : duration
    ctx.fillStyle = 'rgba(9,9,11,0.5)'
    ctx.fillRect(0, 0, (start / duration) * w, h)
    ctx.fillRect((end / duration) * w, 0, w - (end / duration) * w, h)
    if (playPos != null) {
      ctx.fillStyle = '#34d399'
      ctx.fillRect((playPos / duration) * w - 1, 0, 2, h)
    }
  }, [peaks, size.w, duration, slot, playPos])

  // Keep the playhead visible while zoomed: follow it when it leaves the window.
  useEffect(() => {
    if (playPos == null || zoom <= 1 || dragRef.current) return
    const left = clamp(view, 0, 1 - 1 / zoom) * duration
    const span = duration / zoom
    if (playPos < left || playPos > left + span) {
      setView(clamp(playPos / duration - 0.1 / zoom, 0, 1 - 1 / zoom))
    }
  }, [playPos])

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return undefined
    const onWheel = (event) => {
      event.preventDefault()
      if (event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
        const delta = (event.shiftKey ? event.deltaY : event.deltaX) > 0 ? 1 : -1
        setZoom((z) => {
          setView((v) => clamp(v + (delta * 0.15) / z, 0, 1 - 1 / z))
          return z
        })
        return
      }
      const rect = canvas.getBoundingClientRect()
      const fraction = clamp((event.clientX - rect.left) / rect.width, 0, 1)
      setZoom((previousZoom) => {
        const nextZoom = clamp(previousZoom * (event.deltaY < 0 ? 1.3 : 1 / 1.3), 1, 64)
        setView((previousView) => {
          const cursor = previousView * duration + fraction * (duration / previousZoom)
          const upcoming = duration / nextZoom
          return clamp(cursor - fraction * upcoming, 0, duration - upcoming) / duration
        })
        return nextZoom
      })
    }
    canvas.addEventListener('wheel', onWheel, { passive: false })
    return () => canvas.removeEventListener('wheel', onWheel)
  }, [duration])

  useEffect(() => {
    const onMove = (event) => {
      const drag = dragRef.current
      const canvas = canvasRef.current
      if (!drag || !canvas) return
      const w = canvas.clientWidth
      if (w === 0) return
      if (drag.mode === 'over') {
        const ow = overRef.current ? overRef.current.clientWidth : w
        setView(clamp(drag.startView + (event.clientX - drag.startX) / ow, 0, 1 - 1 / zoom))
        return
      }
      if (drag.mode === 'pan') {
        const span = duration / zoom
        const delta = ((event.clientX - drag.startX) / w) * span
        setView(clamp(drag.startView - delta / duration, 0, 1 - 1 / zoom))
        return
      }
      const rect = canvas.getBoundingClientRect()
      const x = clamp(event.clientX - rect.left, 0, w)
      const span = duration / zoom
      const startSec = clamp(view, 0, 1 - 1 / zoom) * duration
      const sec = clamp(startSec + (x / w) * span, 0, duration)
      if (drag.mode === 'start') {
        const limit = slot && slot.end != null ? slot.end : duration
        call('update_key', { bank, key: keyId, patch: { start: Math.min(sec, limit) } })
      } else {
        const limit = slot ? slot.start || 0 : 0
        call('update_key', { bank, key: keyId, patch: { end: Math.max(sec, limit) } })
      }
    }
    const onUp = () => {
      dragRef.current = null
    }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
    return () => {
      window.removeEventListener('mousemove', onMove)
      window.removeEventListener('mouseup', onUp)
    }
  }, [bank, keyId, duration, zoom, view, slot])

  function onMouseDown(event) {
    const canvas = canvasRef.current
    if (!canvas || !slot) return
    const rect = canvas.getBoundingClientRect()
    const w = rect.width
    const x = event.clientX - rect.left
    const span = duration / zoom
    const startSec = clamp(view, 0, 1 - 1 / zoom) * duration
    const start = slot.start || 0
    const end = slot.end != null ? slot.end : duration
    const startX = ((start - startSec) / span) * w
    const endX = ((end - startSec) / span) * w
    let mode = null
    if (Math.abs(x - startX) <= 8) mode = 'start'
    else if (Math.abs(x - endX) <= 8) mode = 'end'
    else if (zoom > 1) mode = 'pan'
    if (!mode) return
    event.preventDefault()
    dragRef.current = { mode, startX: event.clientX, startView: view }
  }

  function zoomBy(factor) {
    const nextZoom = clamp(zoom * factor, 1, 64)
    const centre = clamp(view, 0, 1 - 1 / zoom) + 0.5 / zoom
    setView(clamp(centre - 0.5 / nextZoom, 0, 1 - 1 / nextZoom))
    setZoom(nextZoom)
  }

  function onOverDown(event) {
    const canvas = overRef.current
    if (!canvas || zoom <= 1) return
    const rect = canvas.getBoundingClientRect()
    const f = (event.clientX - rect.left) / rect.width
    const left = clamp(view, 0, 1 - 1 / zoom)
    let startView = left
    if (f < left || f > left + 1 / zoom) {
      startView = clamp(f - 0.5 / zoom, 0, 1 - 1 / zoom)
      setView(startView)
    }
    event.preventDefault()
    dragRef.current = { mode: 'over', startX: event.clientX, startView }
  }

  function onDoubleClick() {
    if (!slot) return
    call('update_key', { bank, key: keyId, patch: { start: 0, end: null } })
  }

  function setTime(which, raw) {
    if (raw === '') return
    const value = Number(raw)
    if (!Number.isFinite(value)) return
    if (which === 'start') {
      const limit = slot && slot.end != null ? slot.end : duration
      call('update_key', { bank, key: keyId, patch: { start: clamp(value, 0, Math.max(0, limit - 0.01)) } })
    } else {
      const limit = slot ? slot.start || 0 : 0
      call('update_key', { bank, key: keyId, patch: { end: clamp(value, limit + 0.01, duration) } })
    }
  }

  const viewLeft = clamp(view, 0, 1 - 1 / zoom)
  const selStart = slot ? slot.start || 0 : 0
  const selEnd = slot && slot.end != null ? slot.end : duration
  const btn =
    'h-6 min-w-[24px] rounded border border-zinc-300/80 px-1.5 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 disabled:opacity-40 dark:border-zinc-700 dark:text-zinc-300'
  const timeInput =
    'w-16 rounded border border-zinc-300/80 bg-white px-1 tabular-nums text-zinc-700 outline-none dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200'

  return (
    <div className="space-y-1">
      <div className="flex items-center gap-3 text-[length:calc(11px*var(--ts))] text-zinc-500">
        {title}
        <span className="flex items-center gap-1 tabular-nums">
          {t('waveform.start')}
          <input
            type="number"
            min="0"
            max={duration}
            step="0.01"
            value={startText ?? selStart.toFixed(2)}
            onFocus={() => setStartText(selStart.toFixed(2))}
            onBlur={() => setStartText(null)}
            onChange={(event) => {
              setStartText(event.target.value)
              setTime('start', event.target.value)
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') setTime('start', event.currentTarget.value)
            }}
            className={timeInput}
          />
        </span>
        <span className="flex items-center gap-1 tabular-nums">
          {t('waveform.end')}
          <input
            type="number"
            min="0"
            max={duration}
            step="0.01"
            value={endText ?? selEnd.toFixed(2)}
            onFocus={() => setEndText(selEnd.toFixed(2))}
            onBlur={() => setEndText(null)}
            onChange={(event) => {
              setEndText(event.target.value)
              setTime('end', event.target.value)
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') setTime('end', event.currentTarget.value)
            }}
            className={timeInput}
          />
        </span>
        <span className="tabular-nums">{t('waveform.length')} {fmt(Math.max(0, selEnd - selStart))}</span>
        <span className="hidden flex-1 truncate text-[length:calc(10px*var(--ts))] text-zinc-500 lg:inline">{t('waveform.hint')}</span>
        <div className="ml-auto flex items-center gap-1">
          <button type="button" className={btn} disabled={zoom <= 1} onClick={() => zoomBy(1 / 1.6)} title={t('waveform.zoomOut')}>
            −
          </button>
          <span className="w-10 text-center tabular-nums">{Math.round(zoom * 10) / 10}×</span>
          <button type="button" className={btn} disabled={zoom >= 64} onClick={() => zoomBy(1.6)} title={t('waveform.zoomIn')}>
            +
          </button>
          <button
            type="button"
            className={btn}
            disabled={zoom <= 1}
            onClick={() => {
              setZoom(1)
              setView(0)
            }}
          >
            {t('waveform.fit')}
          </button>
          {actions}
        </div>
      </div>
      <div
        ref={wrapRef}
        className="relative h-24 w-full overflow-hidden rounded-md border border-zinc-300/70 bg-zinc-200/80 dark:border-zinc-700 dark:bg-zinc-900"
      >
        <canvas
          ref={canvasRef}
          className={'absolute inset-0 h-full w-full ' + (zoom > 1 ? 'cursor-grab' : 'cursor-crosshair')}
          onMouseDown={onMouseDown}
          onDoubleClick={onDoubleClick}
        />
      </div>
      <div className="relative h-7 w-full overflow-hidden rounded border border-zinc-300/70 bg-zinc-100 dark:border-zinc-800 dark:bg-zinc-950">
        <canvas
          ref={overRef}
          className={'absolute inset-0 h-full w-full ' + (zoom > 1 ? 'cursor-pointer' : '')}
          onMouseDown={onOverDown}
        />
        {zoom > 1 && (
          <div
            className="pointer-events-none absolute inset-y-0 rounded-sm border-2 border-violet-400 bg-violet-400/15"
            style={{ left: viewLeft * 100 + '%', width: 100 / zoom + '%' }}
          />
        )}
      </div>
    </div>
  )
}
