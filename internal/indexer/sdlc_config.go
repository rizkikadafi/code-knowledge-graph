package indexer

import (
	_ "embed"
	"fmt"

	"gopkg.in/yaml.v3"
)

//go:embed sdlc.yaml
var sdlcConfigYAML []byte

type SDLCConfig struct {
	Entities  map[string]EntityConfig  `yaml:"entities"`
	Traversal map[string]TraversalPath `yaml:"traversal"`
}

type EntityConfig struct {
	Transformer string            `yaml:"transformer"`
	Traversal   []TraversalSource `yaml:"traversal,omitempty"`
}

type TraversalSource struct {
	Source string `yaml:"source"`
	Key    string `yaml:"key"`
}

type TraversalPath struct {
	Path []TraversalStep `yaml:"path"`
}

type TraversalStep struct {
	Table string `yaml:"table"`
	Key   string `yaml:"key"`
	Value string `yaml:"value"`
}

func LoadSDLCConfig() (*SDLCConfig, error) {
	var config SDLCConfig
	if err := yaml.Unmarshal(sdlcConfigYAML, &config); err != nil {
		return nil, fmt.Errorf("parse sdlc.yaml: %w", err)
	}
	return &config, nil
}

func (c *SDLCConfig) GetTraversalPath(source string) (TraversalPath, bool) {
	path, ok := c.Traversal[source]
	return path, ok
}

func (c *SDLCConfig) EntityNames() []string {
	names := make([]string, 0, len(c.Entities))
	for name := range c.Entities {
		names = append(names, name)
	}
	return names
}
