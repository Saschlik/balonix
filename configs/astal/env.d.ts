declare const SRC: string

declare module "inline:*" {
    const content: string
    export default content
}

declare module "*.scss" {
    const content: string
    export default content
}

declare module "*.blp" {
    const content: string
    export default content
}

declare module "*.css" {
    const content: string
    export default content
}

declare module "gi://Gsk" {
    const Gsk: any
    export default Gsk
}

declare module "gi://Graphene" {
    const Graphene: any
    export default Graphene
}
