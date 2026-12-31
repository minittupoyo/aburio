// aburioのUIをMyGoのネイティブUIに移せるか確かめる試作
package main

import (
	"log"
	"path/filepath"

	"github.com/egoist/mygo"
	"github.com/egoist/mygo/audio"
	"github.com/egoist/mygo/ui"
)

func main() {
	audio.SetLatency(audio.LatencyPlayback)
	mygo.App.WhenReady(func() {
		a := newApp()
		dir, err := dataDir()
		if err == nil {
			var l *Library
			l, a.libPath, err = loadLibrary(filepath.Join(dir, "aburio"))
			a.lib.Set(l)
			a.volume.Set(l.Volume)
		}
		if err != nil {
			a.notice = err.Error()
		}
		a.applyAppearance()
		a.pages.Set([]*Page{newPage(Route{Kind: KindHome})})
		a.updater = newUpdater()
		a.started = func() {
			go a.updater.cleanUp()
			if a.settings().CheckUpdates {
				a.checkUpdate(false)
			}
		}
		mygo.NowPlaying.OnCommand(a.onMedia)
		mygo.NewWindow(mygo.WindowOptions{
			Title: "aburio", Width: 1280, Height: 820, MinWidth: 960, MinHeight: 640,
			TitleBarStyle: mygo.TitleBarHidden,
			Content:       ui.View(a.view),
		})
	})
	if err := mygo.App.Run(); err != nil {
		log.Fatal(err)
	}
}
