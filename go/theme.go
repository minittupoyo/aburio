package main

import (
	"bytes"
	"image"
	"image/color"

	"github.com/Nadim147c/material/v2"
	mcolor "github.com/Nadim147c/material/v2/color"
	"github.com/Nadim147c/material/v2/dynamic"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
	"golang.org/x/image/draw"
)

// Scheme はM3の色の役割のうち使うもの
type Scheme struct {
	Primary, OnPrimary                              s.Color
	SecondaryContainer, OnSecondaryContainer        s.Color
	Surface, ContainerLow, Container, ContainerHigh s.Color
	OnSurface, OnSurfaceVariant, InverseSurface     s.Color
	InverseOnSurface, Error, OnError                s.Color
}

// Schemes はライトとダークの組
type Schemes struct{ Light, Dark Scheme }

func scheme(src material.Source, dark bool) (Scheme, error) {
	c, err := material.Generate(src, material.WithDark(dark),
		material.WithVariant(dynamic.VariantExpressive), material.WithVersion(dynamic.Version2025))
	if err != nil {
		return Scheme{}, err
	}
	rgb := func(c mcolor.ARGB) s.Color { return s.RGB(c.Red(), c.Green(), c.Blue()) }
	return Scheme{
		Primary: rgb(c.Primary), OnPrimary: rgb(c.OnPrimary),
		SecondaryContainer: rgb(c.SecondaryContainer), OnSecondaryContainer: rgb(c.OnSecondaryContainer),
		Surface: rgb(c.Surface), ContainerLow: rgb(c.SurfaceContainerLow),
		Container: rgb(c.SurfaceContainer), ContainerHigh: rgb(c.SurfaceContainerHigh),
		OnSurface: rgb(c.OnSurface), OnSurfaceVariant: rgb(c.OnSurfaceVariant),
		InverseSurface: rgb(c.InverseSurface), InverseOnSurface: rgb(c.InverseOnSurface),
		Error: rgb(c.Error), OnError: rgb(c.OnError),
	}, nil
}

func schemes(src material.Source) (Schemes, error) {
	light, err := scheme(src, false)
	if err != nil {
		return Schemes{}, err
	}
	dark, err := scheme(src, true)
	return Schemes{light, dark}, err
}

func defaultSchemes() Schemes {
	c, err := schemes(material.FromColor(color.RGBA{0xff, 0x4e, 0x45, 0xff}))
	if err != nil {
		panic(err)
	}
	return c
}

// schemesFromImage はジャケットから配色を作る
func schemesFromImage(data []byte) (Schemes, error) {
	img, _, err := image.Decode(bytes.NewReader(data))
	if err != nil {
		return Schemes{}, err
	}
	small := image.NewRGBA(image.Rect(0, 0, 64, 64))
	draw.ApproxBiLinear.Scale(small, small.Bounds(), img, img.Bounds(), draw.Src, nil)
	return schemes(material.FromImage(small))
}

func (c Scheme) theme(dark bool) *ui.Theme {
	t := *ui.LightTheme()
	if dark {
		t = *ui.DarkTheme()
	}
	t.Font = fontFamily
	t.Background, t.Text, t.TextMuted = c.Surface, c.OnSurface, c.OnSurfaceVariant
	t.Accent, t.AccentText, t.Focus = c.Primary, c.OnPrimary, c.Primary
	t.AccentHover, t.AccentPressed = c.Primary.Alpha(0.9), c.Primary.Alpha(0.8)
	t.Selection = c.Primary.Alpha(0.3)
	t.Inverse, t.InverseText = c.InverseSurface, c.InverseOnSurface
	t.Danger = c.Error
	t.InactiveAccent = s.Color{}
	t.Scrollbar = c.OnSurfaceVariant.Alpha(0.4)
	return &t
}
