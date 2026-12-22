package basic

func PortSplitTransformPipeline(s string) (base string, transforms []string) {
	split := splitTransformPipeline(s)
	return split.base, split.transformExprs
}
