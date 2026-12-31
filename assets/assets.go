// Package assets はRust版と共有する素材を埋め込む
package assets

import "embed"

//go:embed icons/*.svg fonts/*.ttf
var FS embed.FS
