"use client";

import React from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@min98/ui";

const TypedTooltipProvider = TooltipProvider as unknown as React.FC<{
  delayDuration?: number;
  children: React.ReactNode;
}>;

interface AppTooltipProps {
  content: React.ReactNode;
  side?: "top" | "right" | "bottom" | "left";
  delayDuration?: number;
  children: React.ReactElement;
}

/** Wraps a single child trigger element with `@min98/ui` Tooltip primitives. */
export const AppTooltip: React.FC<AppTooltipProps> = ({
  content,
  side = "top",
  delayDuration = 150,
  children,
}) => {
  return (
    <TypedTooltipProvider delayDuration={delayDuration}>
      <Tooltip>
        <TooltipTrigger asChild>{children}</TooltipTrigger>
        <TooltipContent side={side}>{content}</TooltipContent>
      </Tooltip>
    </TypedTooltipProvider>
  );
};
